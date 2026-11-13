//! Candidate output assembly.
//!
//! Every display value here comes from a product [`AxesSolution`]. The adapter
//! adds no locator, formatter or placement math; the one derived value is
//! `anchor_px`, which the product does not expose as a field and which is
//! reconstructed from the solved tick segment under the documented endpoint
//! order (see [`anchor_from_segment`]).

use std::collections::BTreeMap;

use matplotlib_gx_core::solve::axes::{
    AxesRequest, AxesSolution, AxisSolution, HorizontalAlign, TickDirection, VerticalAlign,
};
use serde::Serialize;

use crate::input::{AxisInput, LocatorSpec, SceneInput, TickInput, UseOffsetInput};

/// One solved scene as the comparator schema expects it.
#[derive(Debug, Serialize)]
pub(crate) struct SceneOut {
    pub(crate) id: String,
    pub(crate) status: &'static str,
    pub(crate) canvas_px: [f64; 2],
    pub(crate) dpi: f64,
    pub(crate) figure_bbox_px: [f64; 4],
    pub(crate) axes_rect_requested_px: [f64; 4],
    pub(crate) axes_rect_actual_px: [f64; 4],
    pub(crate) axes_bbox_px: [f64; 4],
    pub(crate) spines: BTreeMap<&'static str, SpineOut>,
    pub(crate) x: AxisOut,
    pub(crate) y: AxisOut,
}

/// One spine segment.
#[derive(Debug, Serialize)]
pub(crate) struct SpineOut {
    pub(crate) visible: bool,
    pub(crate) position: PositionOut,
    pub(crate) endpoints_px: Vec<[f64; 2]>,
}

/// Frozen spine position.
#[derive(Debug, Serialize)]
pub(crate) struct PositionOut {
    pub(crate) kind: &'static str,
    pub(crate) amount_pt: f64,
}

/// One axis output.
#[derive(Debug, Serialize)]
pub(crate) struct AxisOut {
    pub(crate) axis: &'static str,
    pub(crate) requested_limits: [f64; 2],
    pub(crate) effective_limits: [f64; 2],
    pub(crate) locator: LocatorEcho,
    pub(crate) tick_style: TickEcho,
    pub(crate) formatter: FormatterOut,
    pub(crate) ticks: Vec<TickOut>,
}

/// Input locator configuration echoed unchanged.
#[derive(Debug, Serialize)]
pub(crate) struct LocatorEcho {
    pub(crate) kind: String,
    pub(crate) nbins: u32,
    pub(crate) steps: Option<Vec<f64>>,
    pub(crate) integer: bool,
    pub(crate) symmetric: bool,
    pub(crate) prune: String,
    pub(crate) min_n_ticks: u32,
}

/// Input tick style echoed unchanged.
#[derive(Debug, Serialize)]
pub(crate) struct TickEcho {
    pub(crate) direction: String,
    pub(crate) length_pt: f64,
    pub(crate) width_pt: f64,
    pub(crate) pad_pt: f64,
    pub(crate) labelsize_pt: f64,
}

/// Formatter configuration echo plus the solved offset decomposition.
#[derive(Debug, Serialize)]
pub(crate) struct FormatterOut {
    pub(crate) use_offset: UseOffsetInput,
    pub(crate) scientific: bool,
    pub(crate) power_limits: [i32; 2],
    pub(crate) offset_threshold: u32,
    pub(crate) offset: String,
    pub(crate) offset_value: f64,
    pub(crate) order_of_magnitude: i32,
}

/// One located tick.
#[derive(Debug, Serialize)]
pub(crate) struct TickOut {
    pub(crate) loc: f64,
    pub(crate) drawn: bool,
    pub(crate) tick1_visible: bool,
    pub(crate) label1_visible: bool,
    pub(crate) anchor_px: Option<[f64; 2]>,
    pub(crate) segment_px: Option<Vec<[f64; 2]>>,
    pub(crate) label_text: Option<String>,
    pub(crate) label_anchor_px: Option<[f64; 2]>,
    pub(crate) label_ha: Option<&'static str>,
    pub(crate) label_va: Option<&'static str>,
}

/// Build the output for one solved scene.
pub(crate) fn scene_out(
    scene: &SceneInput,
    request: &AxesRequest,
    solution: &AxesSolution,
) -> Result<SceneOut, String> {
    let canvas = request.canvas();
    let width = f64::from(canvas.width_px());
    let height = f64::from(canvas.height_px());
    let rect = solution.bbox();

    let mut spines = BTreeMap::new();
    for (name, spine) in [
        ("bottom", solution.spines().bottom()),
        ("top", solution.spines().top()),
        ("left", solution.spines().left()),
        ("right", solution.spines().right()),
    ] {
        let segment = spine.segment();
        spines.insert(
            name,
            SpineOut {
                visible: true,
                position: PositionOut {
                    kind: "outward",
                    amount_pt: 0.0,
                },
                endpoints_px: vec![
                    [segment.start().x_px(), segment.start().y_px()],
                    [segment.end().x_px(), segment.end().y_px()],
                ],
            },
        );
    }

    let x = axis_out(
        "x",
        &scene.x,
        solution.x_axis(),
        [solution.x_limits().min(), solution.x_limits().max()],
    )?;
    let y = axis_out(
        "y",
        &scene.y,
        solution.y_axis(),
        [solution.y_limits().min(), solution.y_limits().max()],
    )?;

    Ok(SceneOut {
        id: scene.id.clone(),
        status: "solved",
        canvas_px: [width, height],
        dpi: canvas.dpi(),
        figure_bbox_px: [0.0, 0.0, width, height],
        axes_rect_requested_px: [
            rect.left_px(),
            rect.bottom_px(),
            rect.width_px(),
            rect.height_px(),
        ],
        axes_rect_actual_px: [
            rect.left_px(),
            rect.bottom_px(),
            rect.width_px(),
            rect.height_px(),
        ],
        axes_bbox_px: [
            rect.left_px(),
            rect.bottom_px(),
            rect.right_px(),
            rect.top_px(),
        ],
        spines,
        x,
        y,
    })
}

fn axis_out(
    axis: &'static str,
    spec: &AxisInput,
    solved: &AxisSolution,
    effective_limits: [f64; 2],
) -> Result<AxisOut, String> {
    let requested_limits = [
        spec.limits[0].as_f64("limits[0]").map_err(|e| e.message)?,
        spec.limits[1].as_f64("limits[1]").map_err(|e| e.message)?,
    ];
    let locator = locator_echo(&spec.locator)?;
    let tick_style = tick_echo(&spec.tick)?;
    let formatter = FormatterOut {
        use_offset: spec.formatter.use_offset.clone(),
        scientific: spec.formatter.scientific,
        power_limits: spec.formatter.power_limits,
        offset_threshold: spec.formatter.offset_threshold,
        offset: solved.offset().text().to_owned(),
        offset_value: solved.offset().value(),
        order_of_magnitude: solved.offset().order_of_magnitude(),
    };

    let direction = solved.tick_style().direction();
    let mut ticks = Vec::with_capacity(solved.ticks().len());
    for tick in solved.ticks() {
        let geometry = tick.geometry();
        if tick.is_drawn() != geometry.is_some() {
            return Err(format!(
                "{axis} tick {} reports drawn={} with geometry present={}",
                tick.value(),
                tick.is_drawn(),
                geometry.is_some()
            ));
        }
        let mut output = TickOut {
            loc: tick.value(),
            drawn: tick.is_drawn(),
            tick1_visible: true,
            label1_visible: true,
            anchor_px: None,
            segment_px: None,
            label_text: None,
            label_anchor_px: None,
            label_ha: None,
            label_va: None,
        };
        if let Some(geometry) = geometry {
            let segment = geometry.segment();
            let start = [segment.start().x_px(), segment.start().y_px()];
            let end = [segment.end().x_px(), segment.end().y_px()];
            let label_anchor = geometry.label_anchor();
            output.anchor_px = Some(anchor_from_segment(direction, start, end));
            output.segment_px = Some(vec![start, end]);
            output.label_text = Some(tick.label().to_owned());
            output.label_anchor_px = Some([label_anchor.x_px(), label_anchor.y_px()]);
            output.label_ha = Some(horizontal(geometry.horizontal_align()));
            output.label_va = Some(vertical(geometry.vertical_align()));
        }
        ticks.push(output);
    }

    Ok(AxisOut {
        axis,
        requested_limits,
        effective_limits,
        locator,
        tick_style,
        formatter,
        ticks,
    })
}

fn locator_echo(spec: &LocatorSpec) -> Result<LocatorEcho, String> {
    let nbins = u32::try_from(spec.nbins)
        .map_err(|_| format!("locator nbins {} is not a u32", spec.nbins))?;
    Ok(LocatorEcho {
        kind: spec.kind.clone(),
        nbins,
        steps: spec.steps.clone(),
        integer: spec.integer,
        symmetric: spec.symmetric,
        prune: spec.prune.clone(),
        min_n_ticks: spec.min_n_ticks,
    })
}

fn tick_echo(spec: &TickInput) -> Result<TickEcho, String> {
    Ok(TickEcho {
        direction: spec.direction.clone(),
        length_pt: spec.length_pt.as_f64("length_pt").map_err(|e| e.message)?,
        width_pt: spec.width_pt.as_f64("width_pt").map_err(|e| e.message)?,
        pad_pt: spec.pad_pt.as_f64("pad_pt").map_err(|e| e.message)?,
        labelsize_pt: spec
            .labelsize_pt
            .as_f64("labelsize_pt")
            .map_err(|e| e.message)?,
    })
}

/// Display position of the tick on the spine.
///
/// `TickGeometry` carries the solved segment and label anchor only. The spine
/// point follows from the product's documented endpoint order: `out` and `in`
/// start on the spine, `inout` spans half either side, so its midpoint is the
/// spine point. This is a field derivation, not placement math: the value is
/// the solved segment's own arithmetic midpoint.
fn anchor_from_segment(direction: TickDirection, start: [f64; 2], end: [f64; 2]) -> [f64; 2] {
    match direction {
        TickDirection::Out | TickDirection::In => start,
        TickDirection::InOut => [(start[0] + end[0]) / 2.0, (start[1] + end[1]) / 2.0],
    }
}

fn horizontal(align: HorizontalAlign) -> &'static str {
    match align {
        HorizontalAlign::Left => "left",
        HorizontalAlign::Center => "center",
        HorizontalAlign::Right => "right",
    }
}

fn vertical(align: VerticalAlign) -> &'static str {
    match align {
        VerticalAlign::Top => "top",
        VerticalAlign::Center => "center",
        VerticalAlign::CenterBaseline => "center_baseline",
        VerticalAlign::Baseline => "baseline",
        VerticalAlign::Bottom => "bottom",
    }
}
