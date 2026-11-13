//! Neutral scene input: schema decode, override replay and the single
//! conversion into [`matplotlib_gx_core::solve::axes`] requests.
//!
//! The adapter owns no range, style or formatter validation. `AxesRequest::new`
//! and the shared locator/formatter are the gates; this module only decodes the
//! frozen input, replays reject overrides on a JSON document, and translates a
//! product `AxesError` back into the reject category named by `scenes.json`.
//!
//! Numeric fields use [`LooseNumber`] so a reject override can carry `-1`,
//! `0`, `"nan"` or `"inf"` exactly as the input file spells them. Base scenes
//! are plain numbers and are decoded through the same path.

use std::collections::BTreeMap;

use matplotlib_gx_core::solve::axes::{
    AxesError, AxesRect, AxesRequest, AxisConfig, AxisRange, Canvas, LabelStyle, OffsetMode,
    TickDirection, TickStyle,
};
use serde::Deserialize;
use serde::Serialize;
use serde_json::Value;

/// Input schema version the adapter understands.
pub(crate) const SCHEMA_VERSION: u32 = 1;
/// Suite identifier shared by the neutral input, the oracle and the candidate.
pub(crate) const SUITE_ID: &str = "c05-linear-axes";

/// A finite or deliberately non-finite number spelled as a JSON number or as
/// the strings the reject fixtures use.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub(crate) enum LooseNumber {
    /// Plain JSON number.
    Number(f64),
    /// `"nan"`, `"inf"` or `"-inf"`, as accepted by the oracle input reader.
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
///
/// `category` is present when the failure is one of the reject categories the
/// input file names; the reject path compares it against `rejects[].reject`.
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

/// Frozen units, rcParams and artist defaults from `schema.md`.
#[derive(Debug, Clone, Deserialize)]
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

/// Frozen rcParams block. Every key is typed so schema drift fails decode;
/// only `axes.unicode_minus` is forwarded to the product.
#[allow(dead_code)]
#[derive(Debug, Clone, Deserialize)]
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

/// Frozen locator defaults.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct LocatorDefaults {
    pub(crate) kind: String,
    pub(crate) steps: Option<Vec<f64>>,
    pub(crate) integer: bool,
    pub(crate) symmetric: bool,
    pub(crate) prune: String,
    pub(crate) min_n_ticks: u32,
}

impl LocatorDefaults {
    fn executes(&self, spec: &LocatorSpec) -> bool {
        spec.kind == self.kind
            && spec.steps == self.steps
            && spec.integer == self.integer
            && spec.symmetric == self.symmetric
            && spec.prune == self.prune
            && spec.min_n_ticks == self.min_n_ticks
    }
}

/// Frozen formatter defaults.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct FormatterDefaults {
    pub(crate) use_math_text: bool,
    pub(crate) use_locale: bool,
    pub(crate) usetex: bool,
}

fn same_set(actual: &[String], expected: &[&str]) -> bool {
    let mut actual: Vec<&str> = actual.iter().map(String::as_str).collect();
    let mut expected: Vec<&str> = expected.to_vec();
    actual.sort_unstable();
    expected.sort_unstable();
    actual == expected
}

impl Frozen {
    /// Refuse a frozen block whose declared units or artists differ from what
    /// this adapter executes. `validate-scenes` remains the gate for the schema
    /// text; this check stops the adapter from emitting a file whose declared
    /// conventions it did not run.
    fn check_executable(&self) -> Result<(), AdapterError> {
        for (label, actual, expected) in [
            (
                "frozen.display_units",
                self.display_units.as_str(),
                "physical_pixels",
            ),
            ("frozen.origin", self.origin.as_str(), "bottom_left"),
            (
                "frozen.x_axis_direction",
                self.x_axis_direction.as_str(),
                "right",
            ),
            (
                "frozen.y_axis_direction",
                self.y_axis_direction.as_str(),
                "up",
            ),
            (
                "frozen.points_to_pixels",
                self.points_to_pixels.as_str(),
                "pt * dpi / 72, applied once at the display boundary",
            ),
            (
                "frozen.axes_rect_convention",
                self.axes_rect_convention.as_str(),
                "[left_px, bottom_px, width_px, height_px]",
            ),
            (
                "frozen.spine_position",
                self.spine_position.as_str(),
                "outward 0 pt",
            ),
            ("frozen.minor_ticks", self.minor_ticks.as_str(), "disabled"),
            ("frozen.grid", self.grid.as_str(), "disabled"),
        ] {
            if actual != expected {
                return Err(AdapterError::unsupported(format!(
                    "{label} must be {expected:?}, got {actual:?}"
                )));
            }
        }
        for (label, actual, expected) in [
            (
                "frozen.spine_sides",
                &self.spine_sides,
                &["bottom", "top", "left", "right"][..],
            ),
            (
                "frozen.major_tick_sides",
                &self.major_tick_sides,
                &["bottom", "left"][..],
            ),
            (
                "frozen.major_label_sides",
                &self.major_label_sides,
                &["bottom", "left"][..],
            ),
        ] {
            if !same_set(actual, expected) {
                return Err(AdapterError::unsupported(format!(
                    "{label} must be {expected:?}, got {actual:?}"
                )));
            }
        }
        if self.device_pixel_ratio_applied {
            return Err(AdapterError::unsupported(
                "frozen.device_pixel_ratio_applied must be false; the product applies pt*dpi/72 once",
            ));
        }
        let locator = &self.locator;
        if locator.kind != "max_n"
            || locator.steps.is_some()
            || locator.integer
            || locator.symmetric
            || locator.prune != "none"
            || locator.min_n_ticks != 2
        {
            return Err(AdapterError::unsupported(
                "adapter only executes MaxNLocator with the frozen defaults",
            ));
        }
        let formatter = &self.formatter;
        if formatter.use_math_text || formatter.use_locale || formatter.usetex {
            return Err(AdapterError::unsupported(
                "adapter only executes ScalarFormatter without mathtext, locale or usetex",
            ));
        }
        if self.rcparams.xtick_alignment != "center"
            || self.rcparams.ytick_alignment != "center_baseline"
        {
            return Err(AdapterError::unsupported(
                "tick label alignment is fixed to center / center_baseline",
            ));
        }
        Ok(())
    }
}

/// One solved scene.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SceneInput {
    pub(crate) id: String,
    pub(crate) canvas: CanvasInput,
    pub(crate) axes_rect_px: [LooseNumber; 4],
    pub(crate) x: AxisInput,
    pub(crate) y: AxisInput,
}

/// Canvas declaration. Dimensions are `i64` so a negative reject decodes.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CanvasInput {
    pub(crate) width_px: i64,
    pub(crate) height_px: i64,
    pub(crate) dpi: f64,
}

/// One axis declaration.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct AxisInput {
    pub(crate) limits: [LooseNumber; 2],
    pub(crate) locator: LocatorSpec,
    pub(crate) formatter: FormatterSpec,
    pub(crate) tick: TickInput,
}

/// Locator configuration. `nbins` is `i64` so a zero reject decodes.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct LocatorSpec {
    pub(crate) kind: String,
    pub(crate) nbins: i64,
    pub(crate) steps: Option<Vec<f64>>,
    pub(crate) integer: bool,
    pub(crate) symmetric: bool,
    pub(crate) prune: String,
    pub(crate) min_n_ticks: u32,
}

/// Scalar-formatter configuration.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct FormatterSpec {
    pub(crate) use_offset: UseOffsetInput,
    pub(crate) scientific: bool,
    pub(crate) power_limits: [i32; 2],
    pub(crate) offset_threshold: u32,
}

/// Additive-offset policy.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum UseOffsetInput {
    /// Let the formatter decide.
    Auto,
    /// Never separate an additive offset.
    Disabled,
    /// Force this additive offset.
    Fixed {
        /// Offset value in data units.
        value: f64,
    },
}

impl UseOffsetInput {
    fn to_mode(&self) -> OffsetMode {
        match self {
            Self::Auto => OffsetMode::Auto,
            Self::Disabled => OffsetMode::Disabled,
            Self::Fixed { value } => OffsetMode::Fixed(*value),
        }
    }
}

/// Tick mark configuration in points.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TickInput {
    pub(crate) direction: String,
    pub(crate) length_pt: LooseNumber,
    pub(crate) width_pt: LooseNumber,
    pub(crate) pad_pt: LooseNumber,
    pub(crate) labelsize_pt: LooseNumber,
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

/// Decode one scene document into a product request.
///
/// Every failure that corresponds to a reject category carries it; anything
/// else is an execution gap and stops the run.
pub(crate) fn build_request(
    scene: &SceneInput,
    frozen: &Frozen,
) -> Result<AxesRequest, AdapterError> {
    frozen.check_executable()?;

    let width = canvas_dimension(scene.canvas.width_px, "canvas.width_px")?;
    let height = canvas_dimension(scene.canvas.height_px, "canvas.height_px")?;
    let canvas = Canvas::new(width, height, scene.canvas.dpi).map_err(|error| match error {
        AxesError::EmptyCanvas => AdapterError::reject(
            "non_positive_canvas",
            "canvas width and height must be positive",
        ),
        AxesError::InvalidDpi { dpi } if dpi.is_finite() => {
            AdapterError::reject("non_positive_dpi", format!("dpi {dpi} is not positive"))
        }
        AxesError::InvalidDpi { dpi } => {
            AdapterError::reject("non_finite_dpi", format!("dpi {dpi} is not finite"))
        }
        other => AdapterError::unsupported(format!("unexpected canvas error: {other}")),
    })?;

    let mut rect_values = [0.0_f64; 4];
    for (slot, value) in rect_values.iter_mut().zip(&scene.axes_rect_px) {
        *slot = value.as_f64("axes_rect_px")?;
    }
    let [left, bottom, rect_width, rect_height] = rect_values;
    let axes_rect = AxesRect::new(left, bottom, rect_width, rect_height).map_err(|error| {
        if rect_values.iter().any(|value| !value.is_finite()) {
            AdapterError::reject("non_finite_axes_rect", format!("axes rect: {error}"))
        } else if rect_width <= 0.0 || rect_height <= 0.0 {
            AdapterError::reject("non_positive_axes_size", format!("axes rect: {error}"))
        } else {
            AdapterError::unsupported(format!("unexpected axes rect error: {error}"))
        }
    })?;

    let x_limits = axis_range(&scene.x.limits, "x")?;
    let y_limits = axis_range(&scene.y.limits, "y")?;

    let x = axis_config(&scene.x, frozen)?;
    let y = axis_config(&scene.y, frozen)?;

    AxesRequest::new(canvas, axes_rect, x_limits, y_limits, x, y).map_err(axes_error)
}

fn canvas_dimension(value: i64, label: &str) -> Result<u32, AdapterError> {
    if value < 0 {
        return Err(AdapterError::reject(
            "non_positive_canvas",
            format!("{label} = {value} is negative"),
        ));
    }
    u32::try_from(value).map_err(|_| {
        AdapterError::unsupported(format!("{label} = {value} exceeds the u32 canvas range"))
    })
}

fn axis_range(limits: &[LooseNumber; 2], axis: &str) -> Result<AxisRange, AdapterError> {
    let low = limits[0].as_f64(&format!("{axis}.limits[0]"))?;
    let high = limits[1].as_f64(&format!("{axis}.limits[1]"))?;
    AxisRange::new(low, high).map_err(|error| match error {
        matplotlib_gx_core::solve::AxisError::NonFiniteRange => AdapterError::reject(
            "non_finite_limit",
            format!("{axis} limits contain a non-finite value"),
        ),
        other => AdapterError::unsupported(format!("unexpected {axis} range error: {other}")),
    })
}

fn axis_config(spec: &AxisInput, frozen: &Frozen) -> Result<AxisConfig, AdapterError> {
    if spec.locator.kind != "max_n" || !frozen.locator.executes(&spec.locator) {
        return Err(AdapterError::unsupported(format!(
            "axis locator {:?} is not the frozen MaxNLocator configuration",
            spec.locator
        )));
    }
    let nbins = usize::try_from(spec.locator.nbins).map_err(|_| {
        AdapterError::unsupported(format!("nbins {} is not a count", spec.locator.nbins))
    })?;

    let tick = TickStyle {
        length_pt: spec.tick.length_pt.as_f64("tick.length_pt")?,
        width_pt: spec.tick.width_pt.as_f64("tick.width_pt")?,
        pad_pt: spec.tick.pad_pt.as_f64("tick.pad_pt")?,
        direction: tick_direction(&spec.tick.direction)?,
    };
    let label = LabelStyle {
        font_size_pt: spec.tick.labelsize_pt.as_f64("tick.labelsize_pt")?,
        unicode_minus: frozen.rcparams.unicode_minus,
        offset_mode: spec.formatter.use_offset.to_mode(),
        scientific: spec.formatter.scientific,
        power_limits: (
            spec.formatter.power_limits[0],
            spec.formatter.power_limits[1],
        ),
        offset_threshold: spec.formatter.offset_threshold as usize,
    };
    Ok(AxisConfig { nbins, tick, label })
}

fn tick_direction(direction: &str) -> Result<TickDirection, AdapterError> {
    match direction {
        "out" => Ok(TickDirection::Out),
        "in" => Ok(TickDirection::In),
        "inout" => Ok(TickDirection::InOut),
        other => Err(AdapterError::reject(
            "invalid_tick_direction",
            format!("unknown tick direction {other:?}"),
        )),
    }
}

pub(crate) fn axes_error(error: AxesError) -> AdapterError {
    match error {
        AxesError::AxesRectOutsideCanvas => AdapterError::reject(
            "axes_outside_canvas",
            "axes rectangle is not inside the canvas",
        ),
        AxesError::DegenerateRange { axis } => {
            AdapterError::reject("zero_span_limit", format!("{axis} view span is zero"))
        }
        AxesError::InvalidStyleParameter { name } => {
            let category = match name {
                "tick_length" => "negative_tick_length",
                "tick_width" => "negative_tick_width",
                "tick_pad" => "negative_tick_pad",
                "label_fontsize" => "non_positive_labelsize",
                _ => {
                    return AdapterError::unsupported(format!("unexpected style parameter {name}"));
                }
            };
            AdapterError::reject(category, format!("rejected style parameter {name}"))
        }
        AxesError::Axis(matplotlib_gx_core::solve::AxisError::InvalidParameter {
            name: "nbins",
        }) => AdapterError::reject("zero_nbins", "nbins is outside 1..=MAX_TICKS"),
        other => AdapterError::unsupported(format!("unexpected solve error: {other}")),
    }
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
