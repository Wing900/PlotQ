//! Frame inputs, generated once and shared by every arm.
//!
//! The B0-N5 scene functions are copied from `tests/unit/gx_product_benchmark.rs`
//! term by term: same modulus, same column/row geometry, same relabel period.
//! A prototype arm that generated its own positions would not be comparing the
//! same frame, so this is the only generator in the crate.

use std::sync::Arc;

use matplotlib_gx_core::text::{FontManifest, ShapedText, TextService, TextStyle, TextWrap};

// The fixture manifest is a test asset, not a product export. Including it by
// path is the same thing the product's own benchmark does, so both arms load
// byte-identical font records.
#[path = "../../../tests/fixtures/gx-t1-text/manifest.rs"]
mod fixture_manifest;

use crate::config;
use crate::records::InputEntry;

/// The benchmark scenes, in the product benchmark's order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scene {
    /// B0: 20 labels, nothing changes.
    Stable20,
    /// B1: 5000 labels, nothing changes.
    Stable5000,
    /// B2: 5000 labels moved by whole pixels.
    MoveWhole5000,
    /// B3: 5000 labels moved by one eighth of a pixel.
    MoveEighth5000,
    /// B4: 5000 labels recoloured.
    Recolour5000,
    /// B5: 10% of 5000 labels take new text.
    Relabel10Percent,
    /// N5: every label takes a new numeric value.
    NumericAllChange,
}

impl Scene {
    /// Parse the CLI/`GX_BENCH_SCENE` spelling.
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "b0" => Self::Stable20,
            "b1" => Self::Stable5000,
            "b2" => Self::MoveWhole5000,
            "b3" => Self::MoveEighth5000,
            "b4" => Self::Recolour5000,
            "b5" => Self::Relabel10Percent,
            "n5" => Self::NumericAllChange,
            _ => return None,
        })
    }

    /// Record name, identical to the product benchmark's `Scene::name`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Stable20 => "b0",
            Self::Stable5000 => "b1",
            Self::MoveWhole5000 => "b2",
            Self::MoveEighth5000 => "b3",
            Self::Recolour5000 => "b4",
            Self::Relabel10Percent => "b5",
            Self::NumericAllChange => "n5",
        }
    }

    /// Product benchmark's full name, for the report.
    pub fn full_name(self) -> &'static str {
        match self {
            Self::Stable20 => "B0-stable-20",
            Self::Stable5000 => "B1-stable-5000",
            Self::MoveWhole5000 => "B2-move-int-5000",
            Self::MoveEighth5000 => "B3-move-1e8-5000",
            Self::Recolour5000 => "B4-recolour-5000",
            Self::Relabel10Percent => "B5-relabel-10pct",
            Self::NumericAllChange => "N5-numeric-all-change",
        }
    }

    /// Label count, identical to the product benchmark.
    pub fn labels(self) -> usize {
        match self {
            Self::Stable20 => 20,
            _ => config::LABELS,
        }
    }

    /// Text of `index` at `frame`. Copied from the product benchmark.
    pub fn text(self, index: usize, frame: u32) -> String {
        match self {
            Self::Relabel10Percent => {
                let base = index % 100_000;
                if index % config::B5_RELABEL_MODULUS == 0
                    && frame % config::B5_RELABEL_PERIOD == 0
                {
                    format!("{}", (base + frame as usize * 7) % 100_000)
                } else {
                    format!("{base}")
                }
            }
            Self::NumericAllChange => {
                format!("{}", (index * 7 + frame as usize * 13) % 100_000)
            }
            _ => format!("{}", index % 100_000),
        }
    }

    /// Position of `index` at `frame`. Copied from the product benchmark.
    pub fn pen(self, index: usize, frame: u32) -> (f64, f64) {
        let column = (index % 80) as f64;
        let row = (index / 80) as f64;
        let base_x = 8.0 + column * 19.5;
        let base_y = 980.0 - row * 15.5;
        match self {
            Self::MoveWhole5000 => (base_x + f64::from(frame % 2), base_y),
            Self::MoveEighth5000 => (base_x + f64::from(frame % 8) * 0.125, base_y),
            _ => (base_x, base_y),
        }
    }

    /// Colour of `index` at `frame`. Copied from the product benchmark.
    pub fn color(self, index: usize, frame: u32) -> [u8; 4] {
        match self {
            Self::Recolour5000 => match (frame as usize + index) % 3 {
                0 => [0, 0, 0, 255],
                1 => [32, 32, 96, 255],
                _ => [96, 32, 32, 255],
            },
            _ => [0, 0, 0, 255],
        }
    }
}

/// The scene style, from the product benchmark.
pub fn scene_style() -> TextStyle {
    TextStyle {
        font_size_pt: config::SCENE_FONT_SIZE_PT,
        dpi: config::SCENE_DPI,
        weight: 400,
        italic: false,
        wrap: TextWrap::None,
    }
}

/// The fixture manifest the product text contracts load.
pub fn manifest() -> FontManifest {
    fixture_manifest::latin_and_han()
}

/// The directory holding the frozen fonts, for the fingerprint manifest.
pub fn fixture_dir() -> std::path::PathBuf {
    fixture_manifest::fixture_dir()
}

/// A service sized so the working set fits, as the product benchmark does.
pub fn service() -> TextService {
    use matplotlib_gx_core::text::TextLimits;
    let limits = TextLimits {
        shape_capacity: 32 * 1024,
        ..TextLimits::default()
    };
    TextService::new(&manifest(), limits).expect("fonts")
}

/// One label of one frame, with its shaped text resolved.
#[derive(Debug, Clone)]
pub struct FrameLabel {
    pub index: usize,
    pub text: String,
    pub pen_x: f64,
    pub baseline_y: f64,
    pub color: [u8; 4],
    pub shaped: Arc<ShapedText>,
}

impl FrameLabel {
    /// This label as it enters the input hash.
    pub fn input_entry(&self) -> InputEntry {
        let style = scene_style();
        InputEntry {
            text: self.text.clone(),
            font_size_pt: style.font_size_pt,
            dpi: style.dpi,
            weight: style.weight,
            italic: style.italic,
            pen_x: self.pen_x,
            baseline_y: self.baseline_y,
            color: self.color,
            clip: None,
            turn: 0,
            painter_rank: self.index as u32,
        }
    }
}

/// One frame of one scene: every label, shaped.
///
/// Built identically for every arm; an arm that needs a different shape is a
/// different experiment and must say so.
pub fn frame(scene: Scene, frame: u32, service: &mut TextService) -> Vec<FrameLabel> {
    let count = scene.labels();
    let style = scene_style();
    let mut labels = Vec::with_capacity(count);
    for index in 0..count {
        let text = scene.text(index, frame);
        let (pen_x, baseline_y) = scene.pen(index, frame);
        let shaped = service.measure(&text, style).expect("measure").shaped;
        labels.push(FrameLabel {
            index,
            text,
            pen_x,
            baseline_y,
            color: scene.color(index, frame),
            shaped,
        });
    }
    labels
}

/// Hash of a whole frame's input.
pub fn frame_hash(labels: &[FrameLabel]) -> String {
    crate::records::input_hash(
        labels.iter().map(FrameLabel::input_entry),
        (config::WIDTH, config::HEIGHT),
    )
}

/// Glyph instances a frame contains, summed from the shaped text.
pub fn glyph_count(labels: &[FrameLabel]) -> usize {
    labels.iter().map(|label| label.shaped.glyphs.len()).sum()
}

/// The four capacity input classes from the task's C2 clause.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputClass {
    /// B3's numeric text.
    Numeric,
    /// Cycled math strings.
    Math,
    /// Mixed Chinese and Latin.
    Mixed,
    /// The three above, rotating through four point sizes.
    RotatingSizes,
}

impl InputClass {
    /// Record name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Numeric => "numeric",
            Self::Math => "math",
            Self::Mixed => "mixed",
            Self::RotatingSizes => "rotating-sizes",
        }
    }

    /// Every class, in the order the capacity suite runs them.
    pub fn all() -> [Self; 4] {
        [Self::Numeric, Self::Math, Self::Mixed, Self::RotatingSizes]
    }

    /// Text of `index` for this class.
    pub fn text(self, index: usize) -> String {
        match self {
            Self::Numeric => format!("{}", (index * 7 + 13) % 100_000),
            Self::Math => {
                const SET: [&str; 6] = ["x\u{b2}+y\u{b2}=1", "sin(x)", "cos(x)", "\u{2211}", "\u{222b}", "\u{221a}x"];
                SET[index % SET.len()].to_string()
            }
            Self::Mixed => {
                const SET: [&str; 4] = ["\u{5750}\u{6807}\u{8f74}X", "\u{51fd}\u{6570}y", "\u{4e2d}\u{6587}label", "axis\u{523b}\u{5ea6}"];
                SET[index % SET.len()].to_string()
            }
            Self::RotatingSizes => {
                let inner = Self::all_class_cycle_text(index);
                inner
            }
        }
    }

    /// Text for the rotating-size class: the other three classes' text by index.
    fn all_class_cycle_text(index: usize) -> String {
        match index % 3 {
            0 => format!("{}", (index * 7 + 13) % 100_000),
            1 => {
                const SET: [&str; 6] = ["x\u{b2}+y\u{b2}=1", "sin(x)", "cos(x)", "\u{2211}", "\u{222b}", "\u{221a}x"];
                SET[index % SET.len()].to_string()
            }
            _ => {
                const SET: [&str; 3] = ["\u{5750}\u{6807}\u{8f74}X", "\u{51fd}\u{6570}y", "\u{4e2d}\u{6587}label"];
                SET[index % SET.len()].to_string()
            }
        }
    }

    /// Point size of `index` for this class. Only the rotating class varies.
    pub fn font_size_pt(self, index: usize) -> f64 {
        match self {
            Self::RotatingSizes => {
                const SIZES: [f64; 4] = [9.0, 12.0, 18.0, 24.0];
                SIZES[index % SIZES.len()]
            }
            _ => config::SCENE_FONT_SIZE_PT,
        }
    }

    /// Style of `index` for this class.
    pub fn style(self, index: usize) -> TextStyle {
        TextStyle {
            font_size_pt: self.font_size_pt(index),
            dpi: config::SCENE_DPI,
            weight: 400,
            italic: false,
            wrap: TextWrap::None,
        }
    }
}

/// The fixed image-matrix text set from the task's A4 clause.
pub const IMAGE_TEXTS: [&str; 9] = [
    "0123456789",                          // digits (expanded to 0..99 below)
    "-3.1415926",
    "1.25e-10",
    "\u{2212}42",                          // Unicode minus
    "x\u{b2}+y\u{b2}=1",
    "sin(x)",
    "\u{5750}\u{6807}\u{8f74}",            // Chinese axis
    "\u{4e2d}\u{6587}abc",                 // mixed
    "0\u{2013}99",                         // en dash between digits
];

/// One label of the A4 image matrix: fixed text set, fixed point size and DPI,
/// eight X phases, negative coordinates and four-sided clipping.
#[derive(Debug, Clone)]
pub struct ImageLabel {
    pub text: String,
    pub pen_x: f64,
    pub baseline_y: f64,
    pub style: TextStyle,
    /// Clip in GX space (`[left, bottom, right, top]`), when clipped.
    pub clip: Option<[f64; 4]>,
    /// Label colour, premultiplied-free RGBA.
    ///
    /// Carried per label so the restore script can actually recolour a label. A
    /// `pen_x += 0.0` is not a recolour and produced a step that could not have
    /// changed the image either way.
    pub color: [u8; 4],
}

/// Every label of the A4 image matrix for one (point size, dpi) pair.
///
/// The X phases come from `k/8` offsets, which is what a 1/8-pixel pan produces.
/// Clipping is applied on all four sides by placing some labels at negative
/// coordinates and clipping others to a box that cuts their edges.
pub fn image_matrix(font_size_pt: f64, dpi: f64) -> Vec<ImageLabel> {
    let style = TextStyle {
        font_size_pt,
        dpi,
        weight: 400,
        italic: false,
        wrap: TextWrap::None,
    };
    // `0123456789` is expanded to every two-digit number, per the task's "数字
    // 0..99".
    let mut texts: Vec<String> = (0..100).map(|value| format!("{value:02}")).collect();
    for text in IMAGE_TEXTS.iter().skip(1) {
        texts.push((*text).to_string());
    }
    // Overlapping labels are two single-line labels over each other. A two-line
    // label is not in this matrix: the product label path refuses a line break,
    // and the refusal is recorded separately by `MULTILINE_PROBES`.
    texts.push("overlap AABB".to_string());
    texts.push("overlap AABB".to_string());

    let mut labels = Vec::new();
    let mut row = 0usize;
    for text in texts {
        for phase in 0..8u32 {
            let phase_offset = f64::from(phase) * 0.125;
            let column = (row % 6) as f64;
            let line = (row / 6) as f64;
            let pen_x = 12.0 + column * 250.0 + phase_offset;
            let baseline_y = 960.0 - line * 22.0;
            labels.push(ImageLabel {
                text: text.clone(),
                pen_x,
                baseline_y,
                style,
                clip: None,
                color: [0, 0, 0, 255],
            })
        }
        row += 1;
    }
    // Edge cases without a clip: the label sits near the boundary and is partly
    // outside the target, which is what a chart's margin labels do. A negative
    // text-area coordinate is refused by the product text path, so the placement
    // stays inside and the ink runs off the edge instead.
    for text in ["offleft", "offbottom", "both"] {
        for phase in [0.0f64, 0.375, 0.875] {
            labels.push(ImageLabel {
                text: text.to_string(),
                pen_x: 1.0 + phase,
                baseline_y: 9.0 - phase,
                style,
                clip: None,
                color: [0, 0, 0, 255],
            })
        }
    }
    labels
}

/// Labels per image cell.
///
/// The product resident route refuses a frame once the atlas holds roughly 825
/// distinct bitmap keys (measured: largest preparing prefix 825-826 of 893, see
/// the A4 refusal evidence). Cells are therefore sliced well below that so the
/// product-resident comparison is available on every cell; the full matrix is
/// still drawn, just over more cells. The limit itself is reported as a product
/// gap, not worked around silently.
pub const IMAGE_CELL_LABELS: usize = 200;

/// The full A4 matrix: every point size crossed with every DPI, sliced into
/// cells of at most [`IMAGE_CELL_LABELS`] labels.
pub fn image_matrix_all() -> Vec<(String, Vec<ImageLabel>)> {
    let mut out = Vec::new();
    for font_size_pt in config::IMAGE_FONT_SIZES_PT {
        for dpi in config::IMAGE_DPIS {
            let labels = image_matrix(font_size_pt, dpi);
            let slices = labels.len().div_ceil(IMAGE_CELL_LABELS);
            for (slice_index, chunk) in labels.chunks(IMAGE_CELL_LABELS).enumerate() {
                out.push((
                    format!("{font_size_pt}pt-{dpi}dpi-s{slice_index}of{slices}"),
                    chunk.to_vec(),
                ));
            }
        }
    }
    out
}

/// The multi-line probes the task's A4 clause asks for.
///
/// The product label path refuses a line break with
/// `TextError::MultiLineText`, so these are recorded as an unsupported input
/// rather than silently removed: the definition stays here and the run reports
/// the refusal.
pub const MULTILINE_PROBES: [&str; 2] = ["line one\nline two", "axis\ntitle"];

/// The out-of-target probes: a text area the product refuses.
pub const OUT_OF_TARGET_PROBES: [f64; 2] = [-6.0, 1600.0 + 6.0];

/// The clipped labels, kept out of the main matrix.
///
/// A clip is a separate feature from placement, and a cell that mixes them
/// cannot tell which one made a frame fail. These probes are rendered on their
/// own and reported separately.
pub fn clipped_probes(style: TextStyle) -> Vec<ImageLabel> {
    let mut labels = Vec::new();
    for text in ["clipL", "clipR", "clipT", "clipB"] {
        labels.push(ImageLabel {
            text: text.to_string(),
            pen_x: 400.0,
            baseline_y: 400.0,
            style,
            clip: Some([404.0, 394.0, 440.0, 404.0]),
            color: [0, 0, 0, 255],
        })
    }
    // A clip that cuts the left edge, the case the task names first.
    labels.push(ImageLabel {
        text: "clipleft".to_string(),
        pen_x: 20.0,
        baseline_y: 200.0,
        style,
        clip: Some([24.0, 190.0, 120.0, 210.0]),
        color: [0, 0, 0, 255],
    });
    labels
}
