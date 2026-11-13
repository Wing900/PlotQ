//! Per-scene output-shape gates shared by oracle and candidate validation.

use std::collections::BTreeMap;

use crate::model::{AxisOutput, AxisSpec, Issue, Scene, SceneOutput, SpineOutput, TickOutput};

/// Geometry tolerance used for identity-level layout checks. This is a
/// structural sanity bound, not the comparison tolerance.
const STRUCTURE_GEOMETRY_PX: f64 = 1e-6;

pub(super) fn check_scene_output(
    output: &SceneOutput,
    input: &Scene,
    location: &str,
    issues: &mut Vec<Issue>,
) {
    if output.status != "solved" {
        issues.push(Issue::error(
            "scene_status",
            location,
            format!("expected status solved, got {}", output.status),
        ));
        return;
    }
    let width = f64::from(input.canvas.width_px);
    let height = f64::from(input.canvas.height_px);
    match output.canvas_px {
        Some([w, h]) if w == width && h == height => {}
        Some([w, h]) => issues.push(Issue::error(
            "output_canvas",
            location,
            format!("canvas [{w}, {h}] differs from [{width}, {height}]"),
        )),
        None => issues.push(Issue::error(
            "output_canvas",
            location,
            "canvas_px is missing",
        )),
    }
    match output.dpi {
        Some(dpi) if dpi == input.canvas.dpi => {}
        Some(dpi) => issues.push(Issue::error(
            "output_dpi",
            location,
            format!("dpi {dpi} differs from {}", input.canvas.dpi),
        )),
        None => issues.push(Issue::error("output_dpi", location, "dpi is missing")),
    }

    let [left, bottom, rect_width, rect_height] = input.axes_rect_px;
    require_close_array4(
        output.axes_rect_requested_px,
        [left, bottom, rect_width, rect_height],
        "output_requested_rect",
        location,
        issues,
    );
    require_close_array4(
        output.figure_bbox_px,
        [0.0, 0.0, width, height],
        "output_figure_bbox",
        location,
        issues,
    );
    if let Some(actual) = output.axes_rect_actual_px {
        for (index, (a, b)) in actual
            .iter()
            .zip([left, bottom, rect_width, rect_height].iter())
            .enumerate()
        {
            if !a.is_finite() || (a - b).abs() > STRUCTURE_GEOMETRY_PX {
                issues.push(Issue::error(
                    "output_actual_rect",
                    format!("{location}.axes_rect_actual_px[{index}]"),
                    format!("{a} differs from requested {b}"),
                ));
            }
        }
        if let Some(bbox) = output.axes_bbox_px {
            let expected = [
                actual[0],
                actual[1],
                actual[0] + actual[2],
                actual[1] + actual[3],
            ];
            for (index, (a, b)) in bbox.iter().zip(expected.iter()).enumerate() {
                if !a.is_finite() || (a - b).abs() > STRUCTURE_GEOMETRY_PX {
                    issues.push(Issue::error(
                        "output_axes_bbox",
                        format!("{location}.axes_bbox_px[{index}]"),
                        format!("{a} differs from {b}"),
                    ));
                }
            }
        } else {
            issues.push(Issue::error(
                "output_axes_bbox",
                location,
                "axes_bbox_px is missing",
            ));
        }
    } else {
        issues.push(Issue::error(
            "output_actual_rect",
            location,
            "axes_rect_actual_px is missing",
        ));
    }

    match &output.spines {
        Some(spines) => check_spines(spines, location, issues),
        None => issues.push(Issue::error(
            "output_spines",
            location,
            "spines are missing",
        )),
    }

    check_axis_output(output.x.as_ref(), &input.x, "x", location, issues);
    check_axis_output(output.y.as_ref(), &input.y, "y", location, issues);
}

fn check_spines(spines: &BTreeMap<String, SpineOutput>, location: &str, issues: &mut Vec<Issue>) {
    let expected = ["bottom", "top", "left", "right"];
    for side in expected {
        let Some(spine) = spines.get(side) else {
            issues.push(Issue::error(
                "spine_missing",
                format!("{location}.spines"),
                format!("{side} spine is missing"),
            ));
            continue;
        };
        if !spine.visible {
            issues.push(Issue::error(
                "spine_visible",
                format!("{location}.spines.{side}"),
                "spine must be visible",
            ));
        }
        if spine.position.kind != "outward" || spine.position.amount_pt != 0.0 {
            issues.push(Issue::error(
                "spine_position",
                format!("{location}.spines.{side}.position"),
                "spine position must be outward 0 pt",
            ));
        }
        if spine.endpoints_px.len() != 2 {
            issues.push(Issue::error(
                "spine_endpoints",
                format!("{location}.spines.{side}.endpoints_px"),
                "expected exactly two endpoints",
            ));
        }
        for (index, point) in spine.endpoints_px.iter().enumerate() {
            if !point_finite(point) {
                issues.push(Issue::error(
                    "spine_endpoint_finite",
                    format!("{location}.spines.{side}.endpoints_px[{index}]"),
                    "endpoint is not finite",
                ));
            }
        }
    }
    if spines.len() != 4 {
        issues.push(Issue::error(
            "spine_count",
            format!("{location}.spines"),
            "expected exactly bottom, top, left and right",
        ));
    }
}

fn check_axis_output(
    output: Option<&AxisOutput>,
    input: &AxisSpec,
    axis: &str,
    location: &str,
    issues: &mut Vec<Issue>,
) {
    let Some(output) = output else {
        issues.push(Issue::error(
            "axis_missing",
            location,
            format!("{axis} axis output is missing"),
        ));
        return;
    };
    let axis_location = format!("{location}.{axis}");
    if output.axis != axis {
        issues.push(Issue::error(
            "axis_name",
            axis_location.clone(),
            format!("expected axis {axis}, got {}", output.axis),
        ));
    }
    if output.requested_limits != input.limits {
        issues.push(Issue::error(
            "requested_limits",
            axis_location.clone(),
            "requested limits do not echo the input",
        ));
    }
    if !output.effective_limits[0].is_finite()
        || !output.effective_limits[1].is_finite()
        || output.effective_limits[0] == output.effective_limits[1]
    {
        issues.push(Issue::error(
            "effective_limits",
            axis_location.clone(),
            "effective limits must be finite with a non-zero span",
        ));
    }
    if output.locator != input.locator {
        issues.push(Issue::error(
            "locator_echo",
            axis_location.clone(),
            "locator echo differs from the input",
        ));
    }
    if output.tick_style != input.tick {
        issues.push(Issue::error(
            "tick_style_echo",
            axis_location.clone(),
            "tick style echo differs from the input",
        ));
    }
    if output.formatter.use_offset != input.formatter.use_offset
        || output.formatter.scientific != input.formatter.scientific
        || output.formatter.power_limits != input.formatter.power_limits
        || output.formatter.offset_threshold != input.formatter.offset_threshold
    {
        issues.push(Issue::error(
            "formatter_echo",
            axis_location.clone(),
            "formatter config echo differs from the input",
        ));
    }
    if !output.formatter.offset_value.is_finite() {
        issues.push(Issue::error(
            "offset_value",
            format!("{axis_location}.formatter.offset_value"),
            "offset value is not finite",
        ));
    }
    if output.ticks.is_empty() {
        issues.push(Issue::error(
            "tick_count",
            format!("{axis_location}.ticks"),
            "no located ticks",
        ));
    }
    for (index, tick) in output.ticks.iter().enumerate() {
        check_tick_output(tick, index, &axis_location, issues);
    }
}

fn check_tick_output(
    tick: &TickOutput,
    index: usize,
    axis_location: &str,
    issues: &mut Vec<Issue>,
) {
    let location = format!("{axis_location}.ticks[{index}]");
    if !tick.loc.is_finite() {
        issues.push(Issue::error(
            "tick_loc",
            location.clone(),
            "tick loc is not finite",
        ));
    }
    if tick.drawn && !tick.tick1_visible {
        issues.push(Issue::error(
            "tick_visibility",
            location.clone(),
            "drawn tick must have a visible tick line",
        ));
    }
    if tick.drawn && !tick.label1_visible {
        issues.push(Issue::error(
            "label_visibility",
            location.clone(),
            "drawn tick must have a visible label",
        ));
    }
    if tick.drawn {
        match tick.anchor_px {
            Some(point) if point_finite(&point) => {}
            _ => issues.push(Issue::error(
                "tick_anchor",
                location.clone(),
                "drawn tick needs a finite anchor_px",
            )),
        }
        match &tick.segment_px {
            Some(segment) if segment.len() == 2 && segment.iter().all(point_finite) => {}
            _ => issues.push(Issue::error(
                "tick_segment",
                location.clone(),
                "drawn tick needs two finite segment endpoints",
            )),
        }
        match &tick.label_text {
            Some(text) if !text.is_empty() => {}
            _ => issues.push(Issue::error(
                "label_text",
                location.clone(),
                "drawn tick needs a label_text",
            )),
        }
        match tick.label_anchor_px {
            Some(point) if point_finite(&point) => {}
            _ => issues.push(Issue::error(
                "label_anchor",
                location.clone(),
                "drawn tick needs a finite label_anchor_px",
            )),
        }
        if tick.label_ha.as_deref().unwrap_or("").is_empty()
            || tick.label_va.as_deref().unwrap_or("").is_empty()
        {
            issues.push(Issue::error(
                "label_alignment",
                location.clone(),
                "drawn tick needs label_ha and label_va",
            ));
        }
    } else {
        if tick.anchor_px.is_some() || tick.segment_px.is_some() || tick.label_anchor_px.is_some() {
            issues.push(Issue::error(
                "non_drawn_geometry",
                location.clone(),
                "non-drawn tick must not carry display geometry",
            ));
        }
    }
}

fn require_close_array4(
    value: Option<[f64; 4]>,
    expected: [f64; 4],
    code: &str,
    location: &str,
    issues: &mut Vec<Issue>,
) {
    match value {
        Some(actual) => {
            for (index, (a, b)) in actual.iter().zip(expected.iter()).enumerate() {
                if !a.is_finite() || (a - b).abs() > STRUCTURE_GEOMETRY_PX {
                    issues.push(Issue::error(
                        code,
                        format!("{location}.{code}[{index}]"),
                        format!("{a} differs from {b}"),
                    ));
                }
            }
        }
        None => issues.push(Issue::error(code, location, "value is missing")),
    }
}

fn point_finite(point: &[f64; 2]) -> bool {
    point[0].is_finite() && point[1].is_finite()
}
