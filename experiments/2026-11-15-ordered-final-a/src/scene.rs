//! Neutral C04 image scene file: types, validation and small parsers.
//!
//! The file is owned by this task. Both image entries read it and neither
//! derives geometry from the other: clip rectangles and Artist points are
//! already display pixels, and line widths are points on both sides.

use std::error::Error;
use std::fmt;

use matplotlib_gx_core::render::primitives::stroke::{LineCap, LineJoin};

/// Driver result alias.
pub type Result<T> = std::result::Result<T, Box<dyn Error>>;

/// One scene file.
#[derive(Debug, serde::Deserialize)]
pub struct Document {
    /// Schema id; must match [`EXPECTED_SCHEMA`].
    pub schema: String,
    /// Scenes. A logical-only scene carries no frames.
    pub scenes: Vec<Scene>,
}

/// Schema id this driver understands.
pub const EXPECTED_SCHEMA: &str = "gx.ordered_frame.v1";

/// One scene: a fixed target and one or more frames drawn into it.
#[derive(Debug, serde::Deserialize)]
pub struct Scene {
    /// Stable scene name, also the output directory name.
    pub name: String,
    /// Requirement number this scene covers.
    pub requirement: u32,
    /// Why the scene exists.
    pub purpose: String,
    /// Fixed target description.
    pub frame: FrameSpec,
    /// `false` for a logical-only scene that produces no image.
    #[serde(default = "default_true")]
    pub image: bool,
    /// Frames, drawn in array order into the same target.
    #[serde(default)]
    pub frames: Vec<FrameBlock>,
    /// Data x range, defaulting to the pixel rectangle.
    #[serde(default)]
    pub x_range: Option<[f64; 2]>,
    /// Data y range, defaulting to the pixel rectangle.
    #[serde(default)]
    pub y_range: Option<[f64; 2]>,
    /// Typed-error cases; no GPU work and no image.
    #[serde(default)]
    pub logical_cases: Vec<LogicalCase>,
    /// Cases this API cannot express, reported instead of faked.
    #[serde(default)]
    pub not_available: Vec<NotAvailable>,
}

/// Fixed physical target.
#[derive(Debug, serde::Deserialize)]
pub struct FrameSpec {
    /// Width in physical pixels.
    pub width: u32,
    /// Height in physical pixels.
    pub height: u32,
    /// DPI used for point-to-pixel width conversion and for the reference.
    pub dpi: f64,
    /// Requested MSAA sample count.
    pub sample_count: u32,
    /// Clear color, `#rrggbb`.
    pub background: String,
    /// Background alpha byte, defaulting to 255.
    ///
    /// A value below 255 makes the frame transparent. The depth route clears
    /// with the premultiplied background and stores premultiplied encoded
    /// bytes, so the export demultiplies once.
    #[serde(default = "default_alpha")]
    pub background_alpha: u8,
}

impl FrameSpec {
    /// Clear color as straight sRGB8 bytes with the declared alpha.
    ///
    /// # Errors
    ///
    /// Rejects a malformed hex color.
    pub fn background_srgb8(&self) -> Result<[u8; 4]> {
        let [r, g, b] = parse_rgb(&self.background)?;
        Ok([r, g, b, self.background_alpha])
    }

    /// Whether the frame has a transparent background.
    pub fn is_transparent(&self) -> bool {
        self.background_alpha < 255
    }
}

/// One frame of a scene.
#[derive(Debug, serde::Deserialize)]
pub struct FrameBlock {
    /// Frame index, also the output directory suffix.
    pub index: u32,
    /// Human label.
    pub label: String,
    /// Artists in array order. Array order is the child-list order.
    #[serde(default)]
    pub artists: Vec<Artist>,
    /// Declared order, action rows and draw count.
    #[serde(default)]
    pub expected: Expected,
    /// Named regions with a declared expectation.
    #[serde(default)]
    pub rois: Vec<Roi>,
    /// Deliberately wrong variants used to prove the scene can detect them.
    #[serde(default)]
    pub negative_controls: Vec<NegativeControl>,
}

/// One Artist as the neutral file declares it.
#[derive(Debug, serde::Deserialize)]
pub struct Artist {
    /// Frame slot id; dense in `0..artists.len()`.
    pub slot: u32,
    /// `line` or `path`.
    pub kind: String,
    /// Draw priority; lower paints first.
    pub zorder: f64,
    /// Child-list position; lower paints first on equal `zorder`.
    pub insertion_index: u64,
    /// Visibility; a hidden Artist keeps its slot and clip row.
    #[serde(default = "default_true")]
    pub visible: bool,
    /// Source alpha for the composite route; `None` inherits the color alpha.
    #[serde(default)]
    #[allow(dead_code)]
    pub alpha: Option<f32>,
    /// Stroke style.
    pub style: Style,
    /// Solved physical-pixel clip rectangle, or `None` for no clip.
    pub clip: Option<Rect>,
    /// Polyline points in display pixels, bottom-left origin.
    #[serde(default)]
    pub points: Vec<[f64; 2]>,
    /// Path commands in display pixels.
    #[serde(default)]
    pub commands: Vec<Command>,
}

/// Stroke style shared by lines and paths.
#[derive(Debug, serde::Deserialize)]
pub struct Style {
    /// Width in points, exactly like `Line2D.set_linewidth`.
    pub linewidth_pt: f64,
    /// Opaque `#rrggbb`.
    pub color: String,
    /// `butt`, `square` or `round`.
    pub solid_capstyle: String,
    /// `miter`, `bevel` or `round`.
    pub solid_joinstyle: String,
    /// Miter ratio. Matplotlib has no public equivalent; see the scene file.
    #[serde(default = "default_miter_limit")]
    pub miter_limit: f32,
    /// Optional dash pattern for a line Artist.
    #[serde(default)]
    pub dash: Option<Dash>,
    /// Straight style alpha between 0 and 1. The depth route reads this; the
    /// composite route's per-layer override is a separate field.
    #[serde(default)]
    pub alpha: Option<f32>,
}

/// Dash request in points.
#[derive(Debug, serde::Deserialize)]
pub struct Dash {
    /// Alternating on/off lengths in points.
    pub pattern: Vec<f64>,
    /// Offset in points.
    pub offset_points: f64,
    /// Dash cap.
    pub cap: String,
    /// Dash join.
    pub join: String,
    /// Dash miter ratio.
    pub miter_limit: f32,
}

/// One path command.
#[derive(Debug, serde::Deserialize)]
pub struct Command {
    /// `move`, `line`, `quad`, `cubic` or `close`.
    pub code: String,
    /// Points for the command, in display pixels.
    #[serde(default)]
    pub points: Vec<[f64; 2]>,
}

/// Display-pixel clip rectangle, bottom-left origin.
#[derive(Debug, Clone, Copy, serde::Deserialize)]
pub struct Rect {
    /// Left/first x edge.
    pub x0: f64,
    /// Bottom/first y edge.
    pub y0: f64,
    /// Right/second x edge.
    pub x1: f64,
    /// Top/second y edge.
    pub y1: f64,
}

impl Rect {
    /// Build the product clip rectangle.
    ///
    /// # Errors
    ///
    /// Returns the product's typed error for a non-finite edge.
    pub fn to_clip_rect(self) -> Result<matplotlib_gx_core::draw::clip::ClipRect> {
        Ok(
            matplotlib_gx_core::draw::clip::ClipRect::from_display_pixels(
                self.x0, self.y0, self.x1, self.y1,
            )?,
        )
    }
}

/// Declared order and action rows for one frame.
#[derive(Debug, Default, serde::Deserialize)]
pub struct Expected {
    /// Slot ids in draw order.
    #[serde(default)]
    pub order: Vec<u32>,
    /// One row per draw position.
    #[serde(default)]
    pub actions: Vec<ActionRow>,
    /// Number of slots that encode at least one draw.
    #[serde(default)]
    pub draw_count: Option<usize>,
}

/// Declared outcome for one draw position.
#[derive(Debug, serde::Deserialize)]
pub struct ActionRow {
    /// Slot id at this draw position.
    pub slot: u32,
    /// `unclipped`, `scissor` or `empty`.
    pub outcome: String,
    /// `[x, y, width, height]` for `unclipped` and `scissor`.
    #[serde(default)]
    pub scissor: Option<[u32; 4]>,
}

/// One declared ROI in image space.
#[derive(Debug, serde::Deserialize)]
pub struct Roi {
    /// Stable name.
    pub name: String,
    /// `[left, top, right, bottom]`, half-open.
    pub bounds: [u32; 4],
    /// `background`, `foreground`, `contains_color`, `absent_color` or
    /// `expected_divergence`.
    pub expect: String,
}

/// One deliberately wrong variant of a frame.
#[derive(Debug, serde::Deserialize)]
pub struct NegativeControl {
    /// Stable name.
    pub name: String,
    /// Mutation kind, see the scene file vocabulary.
    pub kind: String,
    /// Frame this control applies to.
    pub frame: u32,
    /// ROI that must change, proving the scene can detect the error.
    pub must_differ_in: String,
    /// Lower bound for changed pixels; 1 is a detectability floor.
    #[serde(default)]
    pub min_changed_pixels: u32,
    /// Why the control exists.
    #[serde(default)]
    pub why: String,
}

/// One typed-error case for a logical-only scene.
#[derive(Debug, serde::Deserialize)]
pub struct LogicalCase {
    /// Stable name.
    pub name: String,
    /// Probe id the driver dispatches on.
    pub probe: String,
    /// The call the driver performs, for the record.
    pub call: String,
    /// Expected product error variant, for an error probe.
    #[serde(default)]
    pub expect_variant: Option<String>,
    /// Expected product value, for a value probe.
    #[serde(default)]
    pub expect_value: Option<String>,
    /// The product value in prose.
    pub expect: String,
}

/// A check this API cannot express, reported instead of faked.
#[derive(Debug, serde::Deserialize)]
pub struct NotAvailable {
    /// Stable name.
    pub name: String,
    /// Why the public surface cannot express it.
    pub reason: String,
    /// Location a product owner can act on.
    #[serde(default)]
    pub locating: String,
}

/// Rejected scene input.
#[derive(Debug)]
pub struct SceneError(String);

impl fmt::Display for SceneError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Error for SceneError {}

/// Build a scene error without a panic path.
pub fn error(message: impl Into<String>) -> Box<dyn Error> {
    Box::new(SceneError(message.into()))
}

fn default_true() -> bool {
    true
}

fn default_miter_limit() -> f32 {
    4.0
}

fn default_alpha() -> u8 {
    255
}

/// Parse `#rrggbb` into sRGB8 bytes.
///
/// # Errors
///
/// Rejects any other spelling; the scene file must stay canonical so both
/// entries read the same color.
pub fn parse_rgb(text: &str) -> Result<[u8; 3]> {
    let body = text
        .strip_prefix('#')
        .ok_or_else(|| error(format!("color {text} must start with '#'")))?;
    if body.len() != 6 || !body.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(error(format!("color {text} must be #rrggbb")));
    }
    let channel = |index: usize| -> Result<u8> {
        let slice = body
            .get(index..index + 2)
            .ok_or_else(|| error("color channel"))?;
        u8::from_str_radix(slice, 16).map_err(|_| error(format!("color {text} channel")))
    };
    Ok([channel(0)?, channel(2)?, channel(4)?])
}

/// Parse a color into unpremultiplied sRGB floats with alpha 1.
///
/// # Errors
///
/// See [`parse_rgb`].
pub fn parse_color(text: &str) -> Result<[f32; 4]> {
    let [r, g, b] = parse_rgb(text)?;
    Ok([
        f32::from(r) / 255.0,
        f32::from(g) / 255.0,
        f32::from(b) / 255.0,
        1.0,
    ])
}

/// Parse a cap name. `projecting` is accepted as Matplotlib's spelling of
/// GX's `square`.
///
/// # Errors
///
/// Rejects any other name.
pub fn parse_cap(text: &str) -> Result<LineCap> {
    match text {
        "butt" => Ok(LineCap::Butt),
        "square" | "projecting" => Ok(LineCap::Square),
        "round" => Ok(LineCap::Round),
        other => Err(error(format!("unsupported cap {other}"))),
    }
}

/// Parse a join name.
///
/// # Errors
///
/// Rejects any other name.
pub fn parse_join(text: &str) -> Result<LineJoin> {
    match text {
        "miter" => Ok(LineJoin::Miter),
        "bevel" => Ok(LineJoin::Bevel),
        "round" => Ok(LineJoin::Round),
        other => Err(error(format!("unsupported join {other}"))),
    }
}

/// A file name must be a plain identifier so a scene cannot escape the run dir.
pub fn safe_id(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}
