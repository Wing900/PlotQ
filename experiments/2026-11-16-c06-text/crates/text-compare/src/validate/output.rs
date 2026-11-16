//! Per-scene output-shape gates shared by oracle and candidate validation.

use crate::model::{Issue, LabelOutput, MetricsOutput, Scene};

pub(super) fn check_scene_output(
    output: &LabelOutput,
    input: &Scene,
    location: &str,
    issues: &mut Vec<Issue>,
) {
    if output.status != "measured" {
        issues.push(Issue::error(
            "scene_status",
            location,
            format!("expected status measured, got {}", output.status),
        ));
        return;
    }
    match &output.text {
        Some(text) if text == &input.text => {}
        Some(text) => issues.push(Issue::error(
            "output_text",
            location,
            format!("text {text:?} differs from input {:?}", input.text),
        )),
        None => issues.push(Issue::error("output_text", location, "text is missing")),
    }
    match &output.style {
        Some(style) if style == &input.style => {}
        Some(_) => issues.push(Issue::error(
            "output_style",
            format!("{location}.style"),
            "style echo differs from the input",
        )),
        None => issues.push(Issue::error("output_style", location, "style is missing")),
    }
    if let Some(metrics) = &output.metrics {
        check_metrics(metrics, location, issues);
    } else {
        issues.push(Issue::error(
            "output_metrics",
            location,
            "metrics are missing",
        ));
    }
    if let Some(glyphs) = &output.glyphs
        && let Some(metrics) = &output.metrics
        && glyphs.len() != metrics.glyph_count
    {
        issues.push(Issue::error(
            "glyph_count_mismatch",
            location,
            format!(
                "glyphs array length {} differs from metrics.glyph_count {}",
                glyphs.len(),
                metrics.glyph_count
            ),
        ));
    }
    if output.font_revision.is_none() {
        issues.push(Issue::error(
            "output_font_revision",
            location,
            "font_revision is missing",
        ));
    }
}

fn check_metrics(metrics: &MetricsOutput, location: &str, issues: &mut Vec<Issue>) {
    for (name, value) in [
        ("advance_px", metrics.advance_px),
        ("ascent_px", metrics.ascent_px),
        ("descent_px", metrics.descent_px),
        ("line_height_px", metrics.line_height_px),
        ("baseline_px", metrics.baseline_px),
    ] {
        if !value.is_finite() {
            issues.push(Issue::error(
                "metric_finite",
                format!("{location}.metrics.{name}"),
                format!("{name} is not finite"),
            ));
        }
    }
    if metrics.advance_px < 0.0 {
        issues.push(Issue::error(
            "metric_advance",
            format!("{location}.metrics.advance_px"),
            "advance_px must be non-negative",
        ));
    }
    if metrics.ascent_px < 0.0 {
        issues.push(Issue::error(
            "metric_ascent",
            format!("{location}.metrics.ascent_px"),
            "ascent_px must be non-negative",
        ));
    }
    if metrics.descent_px < 0.0 {
        issues.push(Issue::error(
            "metric_descent",
            format!("{location}.metrics.descent_px"),
            "descent_px must be non-negative",
        ));
    }
}
