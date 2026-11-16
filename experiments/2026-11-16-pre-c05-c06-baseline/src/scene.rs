//! Fixed scenario inputs for the pre-C05/C06 performance baseline.
//!
//! Every input is generated deterministically from a seed and hashed, so a
//! later run can prove it measured the same workload. Nothing here reads a
//! file: the point sets are pure functions of their index, which keeps the
//! input identity reproducible without a fixture on disk.

use std::sync::Arc;

use matplotlib_gx_core::draw::frame::{FrameSlot, FrameTarget};
use matplotlib_gx_core::model::{Line2D, LineData, LineId, LineStyle};
use matplotlib_gx_core::render::primitives::stroke::{
    LineAppearance, LineRenderRequest, LineView,
};
use matplotlib_gx_core::text::{ShapedText, TextStyle, TextWrap};
use sha2::{Digest, Sha256};

/// Target width in physical pixels.
pub const WIDTH: u32 = 800;
/// Target height in physical pixels.
pub const HEIGHT: u32 = 600;
/// DPI used for point-to-pixel width conversion.
pub const DPI: f64 = 100.0;
/// Tick label font size in points.
pub const LABEL_PT: f64 = 10.0;

/// One scenario's fixed geometry and label set.
pub struct Scenario {
    /// Stable scenario name used in every output row.
    pub name: &'static str,
    /// Lines in painter order.
    pub lines: Vec<Line2D>,
    /// Slot metadata, one per line, in painter order.
    pub slots: Vec<FrameSlot>,
    /// Label strings, in draw order.
    pub labels: Vec<String>,
    /// Label style shared by every tick label.
    pub label_style: TextStyle,
    /// Title string, or empty when the scenario has none.
    pub title: String,
    /// SHA-256 over the canonical description of this scenario's inputs.
    pub input_sha256: String,
    /// Total input points across every line.
    pub total_points: usize,
}

impl Scenario {
    /// Line requests borrowing this scenario's lines.
    pub fn requests(&self) -> Vec<LineRenderRequest<'_>> {
        self.lines
            .iter()
            .map(|line| LineRenderRequest {
                line,
                view: view(),
                appearance: LineAppearance::default(),
                dash: None,
            })
            .collect()
    }
}

/// The f64 data-to-display view shared by every scenario.
pub fn view() -> LineView {
    LineView::from_ranges(
        [0.0, 1.0],
        [0.0, 1.0],
        [f64::from(WIDTH), f64::from(HEIGHT)],
        DPI,
    )
    .expect("view")
}

/// The shared tick label style.
pub fn label_style() -> TextStyle {
    TextStyle {
        font_size_pt: LABEL_PT,
        dpi: DPI,
        weight: 400,
        italic: false,
        wrap: TextWrap::None,
    }
}

/// Build every scenario. Text scenarios carry no lines; stroke scenarios carry
/// no labels; the chart scenario carries both.
pub fn all() -> Vec<Scenario> {
    vec![
        stroke_curve_16k(),
        stroke_curves_100x1k(),
        stroke_short_5000x2(),
        text_only(15),
        text_only(100),
        text_only(500),
        chart_like(),
    ]
}

/// Scenario A1: one 16K-point curve.
fn stroke_curve_16k() -> Scenario {
    let points = sine_points(16_384, 0.0);
    build_stroke("A1-stroke-1x16k", vec![points])
}

/// Scenario A2: 100 curves of 1K points each.
fn stroke_curves_100x1k() -> Scenario {
    let lines = (0..100)
        .map(|index| {
            let phase = f64::from(index) * 0.31;
            let amplitude = 0.02 + 0.001 * f64::from(index);
            sine_points_offset(1024, phase, amplitude, 0.1 + 0.008 * f64::from(index))
        })
        .collect();
    build_stroke("A2-stroke-100x1k", lines)
}

/// Scenario A3: 5000 two-point short lines.
fn stroke_short_5000x2() -> Scenario {
    let lines = (0..5000)
        .map(|index| {
            let column = f64::from(index % 100) / 100.0;
            let row = f64::from(index / 100) / 50.0;
            let x0 = 0.02 + column * 0.96;
            let y0 = 0.02 + row * 0.96;
            vec![[x0, y0], [x0 + 0.004, y0 + 0.004]]
        })
        .collect();
    build_stroke("A3-stroke-5000x2", lines)
}

/// Scenario B: N labels, no geometry.
fn text_only(count: usize) -> Scenario {
    let labels = tick_labels(count);
    let mut hasher = Sha256::new();
    hasher.update(b"text-only");
    hasher.update((count as u64).to_le_bytes());
    for label in &labels {
        hasher.update(label.as_bytes());
        hasher.update([0]);
    }
    Scenario {
        name: match count {
            15 => "B1-text-15",
            100 => "B2-text-100",
            _ => "B3-text-500",
        },
        lines: Vec::new(),
        slots: Vec::new(),
        labels,
        label_style: label_style(),
        title: String::new(),
        input_sha256: format!("{:x}", hasher.finalize()),
        total_points: 0,
    }
}

/// Scenario C: one 16K curve, four axis lines, ~20 ticks, ~15 tick labels,
/// a title and two axis names.
///
/// The product API has no chart assembler, so this builds the closest frame
/// the current interface can express: the curve, the four spines, the tick
/// marks as short lines, and the label strings the T2 layout would produce.
/// The gap is recorded in the report.
fn chart_like() -> Scenario {
    let mut lines: Vec<Vec<[f64; 2]>> = Vec::new();
    // The curve.
    lines.push(sine_points(16_384, 0.0));
    // Four spines of the plot rectangle in normalized display space.
    let (left, right) = (0.12, 0.92);
    let (bottom, top) = (0.12, 0.88);
    lines.push(vec![[left, bottom], [right, bottom]]);
    lines.push(vec![[left, top], [right, top]]);
    lines.push(vec![[left, bottom], [left, top]]);
    lines.push(vec![[right, bottom], [right, top]]);
    // Ten x ticks and ten y ticks as short marks.
    for step in 0..=10 {
        let t = f64::from(step) / 10.0;
        let x = left + (right - left) * t;
        lines.push(vec![[x, bottom - 0.012], [x, bottom]]);
        let y = bottom + (top - bottom) * t;
        lines.push(vec![[left - 0.012, y], [left, y]]);
    }
    let labels = tick_labels(15);
    let mut hasher = Sha256::new();
    hasher.update(b"chart-like");
    for line in &lines {
        for point in line {
            hasher.update(point[0].to_le_bytes());
            hasher.update(point[1].to_le_bytes());
        }
        hasher.update([0xff]);
    }
    for label in &labels {
        hasher.update(label.as_bytes());
        hasher.update([0]);
    }
    let total_points = lines.iter().map(Vec::len).sum();
    let (lines, slots) = materialize("C1-chart-like", lines);
    Scenario {
        name: "C1-chart-like",
        lines,
        slots,
        labels,
        label_style: label_style(),
        title: "Pre-C05 baseline".to_string(),
        input_sha256: format!("{:x}", hasher.finalize()),
        total_points,
    }
}

/// Build a stroke-only scenario from raw point sets.
fn build_stroke(name: &'static str, raw: Vec<Vec<[f64; 2]>>) -> Scenario {
    let mut hasher = Sha256::new();
    hasher.update(name.as_bytes());
    for line in &raw {
        for point in line {
            hasher.update(point[0].to_le_bytes());
            hasher.update(point[1].to_le_bytes());
        }
        hasher.update([0xff]);
    }
    let total_points = raw.iter().map(Vec::len).sum();
    let (lines, slots) = materialize(name, raw);
    Scenario {
        name,
        lines,
        slots,
        labels: Vec::new(),
        label_style: label_style(),
        title: String::new(),
        input_sha256: format!("{:x}", hasher.finalize()),
        total_points,
    }
}

/// Turn raw point sets into committed lines and painter-order slots.
fn materialize(name: &'static str, raw: Vec<Vec<[f64; 2]>>) -> (Vec<Line2D>, Vec<FrameSlot>) {
    let mut lines = Vec::with_capacity(raw.len());
    let mut slots = Vec::with_capacity(raw.len());
    for (index, points) in raw.into_iter().enumerate() {
        let style = LineStyle {
            color: [0.1, 0.3, 0.8, 1.0],
            width_points: 1.5,
            visible: true,
        };
        let line = Line2D::new(
            LineId::new(index as u64 + 1),
            LineData::from_points(points),
            style,
        )
        .expect("line");
        lines.push(line);
        slots.push(FrameSlot {
            slot: index as u32,
            target: FrameTarget::Line(index as u32),
            zorder: index as f64,
            insertion_index: index as u64,
            clip: None,
        });
    }
    let _ = name;
    (lines, slots)
}

/// A sine wave sampled at `count` points over the unit square.
fn sine_points(count: usize, phase: f64) -> Vec<[f64; 2]> {
    sine_points_offset(count, phase, 0.35, 0.0)
}

/// A sine wave with an explicit phase, amplitude and vertical offset.
fn sine_points_offset(count: usize, phase: f64, amplitude: f64, offset: f64) -> Vec<[f64; 2]> {
    (0..count)
        .map(|index| {
            let t = index as f64 / (count.max(2) - 1) as f64;
            let x = 0.02 + 0.96 * t;
            let y = offset + 0.45 + amplitude * (t * 24.0 + phase).sin();
            [x, y]
        })
        .collect()
}

/// A fixed label string set, cycled to reach `count` labels.
///
/// The set is the tick vocabulary the T2 layout produces: plain decimals,
/// a unicode minus, an offset label and a scientific label.
pub fn tick_labels(count: usize) -> Vec<String> {
    const VOCAB: [&str; 15] = [
        "0.0", "0.5", "1.0", "1.5", "2.0", "2.5", "3.0", "3.5", "4.0", "4.5", "5.0",
        "\u{2212}0.5", "\u{2212}1.0", "1e\u{2212}3", "+1.5e0",
    ];
    (0..count).map(|index| VOCAB[index % VOCAB.len()].to_string()).collect()
}

/// Shape every label once and return the handles in draw order.
///
/// Shaping happens outside every timing endpoint; the measured frame only
/// prepares and encodes resident buffers.
pub fn shape_labels(
    service: &mut matplotlib_gx_core::text::TextService,
    scenario: &Scenario,
) -> Vec<Arc<ShapedText>> {
    scenario
        .labels
        .iter()
        .map(|label| {
            service
                .measure_handle(label, scenario.label_style)
                .expect("shape label")
                .0
        })
        .collect()
}
