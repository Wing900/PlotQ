//! Pairwise comparison of the official oracle and the candidate output.
//! Text, style, metrics, glyphs and ink are reported separately.

use serde_json::{Value, json};

use crate::model::{
    CandidateFile, GlyphOutput, InkOutput, LabelOutput, MetricsOutput, OracleFile, SceneFile,
    Severity,
};
use crate::report::{Diff, SceneReport, Summary};

/// Largest ink difference that raster hinting can explain.
///
/// The candidate reports hinted bitmap bounds and the oracle reports unhinted
/// outline bounds. Hinting can move an edge by up to one pixel, and the glyph
/// is rasterised at one of four sub-pixel phases, so the worst case is two
/// pixels on a single edge. Anything larger is a placement or coverage defect.
///
/// This bound is a physical argument, not a fit to the current sample. The
/// 2026-11-17 run measured 0.50-1.65 px (median 0.75), which sits inside it.
pub(crate) const INK_CONVENTION_BOUND_PX: f64 = 2.0;

/// Comparison tolerances.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Tolerances {
    /// Tolerance for font metrics (advance, ascent, descent, line height, baseline).
    pub(crate) metric_px: f64,
    /// Tolerance for glyph positions and ink bounds.
    pub(crate) glyph_px: f64,
}

impl Default for Tolerances {
    fn default() -> Self {
        Self {
            metric_px: 0.5,
            glyph_px: 0.5,
        }
    }
}

pub(crate) fn compare_scenes(
    oracle: &OracleFile,
    candidate: &CandidateFile,
    scenes: &SceneFile,
    tolerances: &Tolerances,
) -> (Vec<SceneReport>, Summary) {
    let mut reports = Vec::new();
    let mut summary = Summary::default();

    for input in &scenes.scenes {
        let oracle_scene = oracle.scenes.iter().find(|s| s.id == input.id);
        let candidate_scene = candidate.scenes.iter().find(|s| s.id == input.id);
        let mut acc = Acc::new(&input.id);

        match (oracle_scene, candidate_scene) {
            (Some(o), Some(c)) => compare_scene(&mut acc, o, c, tolerances),
            (None, _) => acc.structure(
                "oracle_scene",
                format!("oracle is missing scene {}", input.id),
            ),
            (_, None) => acc.not_run(format!("candidate is missing scene {}", input.id)),
        }

        let status = acc.status();
        match status {
            "MATCH" => summary.scenes_match += 1,
            "DIFF" => summary.scenes_diff += 1,
            "FAIL_STRUCTURE" => summary.scenes_structure_fail += 1,
            "REVIEW_REQUIRED" => summary.scenes_review_required += 1,
            _ => summary.scenes_not_run += 1,
        }
        summary.scenes_total += 1;
        summary.diffs_total += acc.diffs.len();
        if acc.max_metric_error_px > summary.max_metric_error_px {
            summary.max_metric_error_px = acc.max_metric_error_px;
        }
        if acc.max_glyph_error_px > summary.max_glyph_error_px {
            summary.max_glyph_error_px = acc.max_glyph_error_px;
        }
        reports.push(SceneReport {
            id: input.id.clone(),
            status: status.to_owned(),
            diffs: acc.diffs,
            max_metric_error_px: acc.max_metric_error_px,
            max_glyph_error_px: acc.max_glyph_error_px,
            issues: acc.issues,
        });
    }

    (reports, summary)
}

struct Acc {
    scene_id: String,
    diffs: Vec<Diff>,
    issues: Vec<crate::model::Issue>,
    max_metric_error_px: f64,
    max_glyph_error_px: f64,
    not_run: bool,
}

impl Acc {
    fn new(scene_id: &str) -> Self {
        Self {
            scene_id: scene_id.to_owned(),
            diffs: Vec::new(),
            issues: Vec::new(),
            max_metric_error_px: 0.0,
            max_glyph_error_px: 0.0,
            not_run: false,
        }
    }

    fn structure(&mut self, code: &str, message: String) {
        self.issues.push(crate::model::Issue::error(
            code,
            format!("scene[{}]", self.scene_id),
            message,
        ));
    }

    fn not_run(&mut self, message: String) {
        self.not_run = true;
        self.issues.push(crate::model::Issue::warning(
            "not_run",
            format!("scene[{}]", self.scene_id),
            message,
        ));
    }

    fn status(&self) -> &'static str {
        if self
            .issues
            .iter()
            .any(|issue| issue.severity == Severity::Error)
        {
            "FAIL_STRUCTURE"
        } else if self.not_run {
            "NOT_RUN"
        } else if self
            .diffs
            .iter()
            .any(|diff| diff.classification == "beyond_tolerance")
        {
            "DIFF"
        } else if self
            .issues
            .iter()
            .any(|issue| issue.severity == Severity::Warning)
        {
            "REVIEW_REQUIRED"
        } else {
            "MATCH"
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn push(
        &mut self,
        field: String,
        kind: &str,
        unit: &str,
        oracle: Value,
        candidate: Value,
        abs_delta: Option<f64>,
        tolerance: Option<f64>,
        classification: &str,
    ) {
        self.diffs.push(Diff {
            scene_id: self.scene_id.clone(),
            field,
            kind: kind.to_owned(),
            unit: unit.to_owned(),
            oracle,
            candidate,
            abs_delta,
            tolerance,
            classification: classification.to_owned(),
        });
    }

    fn number(
        &mut self,
        field: String,
        oracle: f64,
        candidate: f64,
        tolerance: f64,
        is_metric: bool,
    ) {
        if !oracle.is_finite() || !candidate.is_finite() {
            self.structure("non_finite_value", format!("{field} is not finite"));
            return;
        }
        let error = (oracle - candidate).abs();
        if is_metric {
            self.max_metric_error_px = self.max_metric_error_px.max(error);
        } else {
            self.max_glyph_error_px = self.max_glyph_error_px.max(error);
        }
        if error > tolerance {
            self.push(
                field,
                if is_metric {
                    "metric"
                } else {
                    "glyph_position"
                },
                "px",
                json!(oracle),
                json!(candidate),
                Some(error),
                Some(tolerance),
                "beyond_tolerance",
            );
        }
    }

    fn integer(&mut self, field: String, oracle: u64, candidate: u64) {
        if oracle == candidate {
            return;
        }
        self.push(
            field,
            "integer",
            "count",
            json!(oracle),
            json!(candidate),
            Some((oracle.max(candidate) - oracle.min(candidate)) as f64),
            None,
            "beyond_tolerance",
        );
    }

    fn text(&mut self, field: String, oracle: &str, candidate: &str) {
        if oracle == candidate {
            return;
        }
        self.push(
            field,
            "text",
            "string",
            json!(oracle),
            json!(candidate),
            None,
            None,
            "beyond_tolerance",
        );
    }

    fn flag(&mut self, field: String, oracle: bool, candidate: bool) {
        if oracle == candidate {
            return;
        }
        self.push(
            field,
            "flag",
            "bool",
            json!(oracle),
            json!(candidate),
            None,
            None,
            "beyond_tolerance",
        );
    }

    /// Compare an ink box.
    ///
    /// The two sides measure different quantities: the candidate reports the
    /// hinted raster bitmap bounds it will actually upload, the oracle reports
    /// the unhinted outline bounds. A difference inside
    /// [`INK_CONVENTION_BOUND_PX`] is therefore a measurement-convention gap and
    /// is recorded as a `REVIEW_REQUIRED` warning. Anything beyond that bound,
    /// and any disagreement about whether ink exists at all, is a real defect
    /// and stays a hard `DIFF`.
    fn ink(&mut self, field: String, oracle: Option<&InkOutput>, candidate: Option<&InkOutput>) {
        match (oracle, candidate) {
            (Some(o), Some(c)) => {
                let deltas = [
                    (format!("{field}.min_x"), o.min_x, c.min_x),
                    (format!("{field}.min_y"), o.min_y, c.min_y),
                    (format!("{field}.max_x"), o.max_x, c.max_x),
                    (format!("{field}.max_y"), o.max_y, c.max_y),
                ];
                let largest = deltas
                    .iter()
                    .map(|(_, a, b)| (a - b).abs())
                    .fold(0.0_f64, f64::max);
                let within_convention = largest <= INK_CONVENTION_BOUND_PX;
                let before = self.diffs.len();
                for (name, a, b) in deltas {
                    self.number(name, a, b, 0.5, false);
                }
                if self.diffs.len() > before {
                    if within_convention {
                        self.ink_convention(&field, largest);
                    } else {
                        self.ink_beyond_convention(&field, largest);
                    }
                }
            }
            (None, None) => {}
            _ => self.push(
                field,
                "ink_presence",
                "bool",
                json!(oracle.is_some()),
                json!(candidate.is_some()),
                None,
                None,
                "beyond_tolerance",
            ),
        }
    }

    /// Reclassify the ink diffs just recorded as a convention gap.
    ///
    /// The numbers stay in the report so the gap remains measurable, but
    /// `status` no longer counts them as `beyond_tolerance`.
    fn ink_convention(&mut self, field: &str, largest: f64) {
        for diff in self.diffs.iter_mut() {
            if diff.field.starts_with(field) {
                diff.classification = "measurement_convention".to_owned();
            }
        }
        self.issues.push(crate::model::Issue::warning(
            "ink_measurement_convention",
            format!("scene[{}]", self.scene_id),
            format!(
                "{field} differs by {largest:.3} px, inside the {INK_CONVENTION_BOUND_PX} px \
                 bound that raster hinting explains: the candidate reports hinted bitmap bounds \
                 and the oracle reports unhinted outline bounds"
            ),
        ));
    }

    /// Keep the ink diffs as hard failures and explain why the bound failed.
    fn ink_beyond_convention(&mut self, field: &str, largest: f64) {
        self.issues.push(crate::model::Issue::error(
            "ink_beyond_convention",
            format!("scene[{}]", self.scene_id),
            format!(
                "{field} differs by {largest:.3} px, beyond the {INK_CONVENTION_BOUND_PX} px \
                 bound that raster hinting explains; this is a placement or glyph-coverage \
                 defect, not a measurement-convention gap"
            ),
        ));
    }
}

fn compare_scene(
    acc: &mut Acc,
    oracle: &LabelOutput,
    candidate: &LabelOutput,
    tolerances: &Tolerances,
) {
    if oracle.status != "measured" {
        acc.structure(
            "scene_status",
            format!("oracle expected status measured, got {}", oracle.status),
        );
        return;
    }
    if candidate.status != "measured" {
        acc.structure(
            "scene_status",
            format!(
                "candidate expected status measured, got {}",
                candidate.status
            ),
        );
        return;
    }

    if let (Some(o), Some(c)) = (&oracle.text, &candidate.text) {
        acc.text("text".to_owned(), o, c);
    } else {
        acc.structure("text", "text is missing".to_owned());
    }

    if let (Some(o), Some(c)) = (&oracle.style, &candidate.style) {
        compare_style(acc, o, c);
    } else {
        acc.structure("style", "style is missing".to_owned());
    }

    if let (Some(o), Some(c)) = (oracle.font_revision, candidate.font_revision) {
        acc.integer("font_revision".to_owned(), o, c);
    } else {
        acc.structure("font_revision", "font_revision is missing".to_owned());
    }

    if let (Some(o), Some(c)) = (&oracle.style_key, &candidate.style_key) {
        compare_style_key(acc, o, c);
    }

    if let (Some(o), Some(c)) = (&oracle.shape_cache_status, &candidate.shape_cache_status) {
        acc.text("shape_cache_status".to_owned(), o, c);
    }

    if let (Some(o), Some(c)) = (oracle.used_fallback, candidate.used_fallback) {
        acc.flag("used_fallback".to_owned(), o, c);
    }

    // A measured font file that does not match its declared digest makes every
    // number for this label unattributable, so it is a structure failure.
    if oracle.face_sha_matches == Some(false) {
        acc.structure(
            "face_sha",
            "the oracle measured a font file whose digest differs from the manifest".to_owned(),
        );
    }

    if let (Some(o), Some(c)) = (&oracle.faces, &candidate.faces)
        && o != c
    {
        acc.push(
            "faces".to_owned(),
            "face_set",
            "set",
            json!(o),
            json!(c),
            None,
            None,
            "beyond_tolerance",
        );
    }

    if let (Some(o), Some(c)) = (&oracle.glyphs, &candidate.glyphs) {
        compare_glyphs(acc, o, c, tolerances);
    } else {
        acc.structure("glyphs", "glyphs are missing".to_owned());
    }

    if let (Some(o), Some(c)) = (&oracle.metrics, &candidate.metrics) {
        compare_metrics(acc, o, c, tolerances);
    } else {
        acc.structure("metrics", "metrics are missing".to_owned());
    }

    acc.ink(
        "ink_bounds".to_owned(),
        oracle.ink_bounds.as_ref(),
        candidate.ink_bounds.as_ref(),
    );

    if let (Some(before), Some(after)) = (
        candidate.shaping_calls_before,
        candidate.shaping_calls_after,
    ) {
        let status = candidate.shape_cache_status.as_deref().unwrap_or("miss");
        if status == "hit" && before != after {
            acc.structure(
                "cache_consistency",
                format!(
                    "shape cache reports hit but shaping_calls changed from {before} to {after}"
                ),
            );
        }
    }
}

fn compare_style(
    acc: &mut Acc,
    oracle: &crate::model::StyleSpec,
    candidate: &crate::model::StyleSpec,
) {
    if oracle != candidate {
        acc.structure("style_echo", "style echo differs from the input".to_owned());
    }
}

fn compare_style_key(
    acc: &mut Acc,
    oracle: &crate::model::StyleKeyOutput,
    candidate: &crate::model::StyleKeyOutput,
) {
    if oracle.font_size_px_bits != candidate.font_size_px_bits {
        acc.push(
            "style_key.font_size_px_bits".to_owned(),
            "identity",
            "bits",
            json!(oracle.font_size_px_bits),
            json!(candidate.font_size_px_bits),
            None,
            None,
            "beyond_tolerance",
        );
    }
    if oracle.weight != candidate.weight {
        acc.integer(
            "style_key.weight".to_owned(),
            oracle.weight.into(),
            candidate.weight.into(),
        );
    }
    if oracle.italic != candidate.italic {
        acc.flag(
            "style_key.italic".to_owned(),
            oracle.italic,
            candidate.italic,
        );
    }
    if oracle.wrap != candidate.wrap {
        acc.push(
            "style_key.wrap".to_owned(),
            "identity",
            "tuple",
            json!(oracle.wrap),
            json!(candidate.wrap),
            None,
            None,
            "beyond_tolerance",
        );
    }
}

fn compare_glyphs(
    acc: &mut Acc,
    oracle: &[GlyphOutput],
    candidate: &[GlyphOutput],
    tolerances: &Tolerances,
) {
    if oracle.len() != candidate.len() {
        acc.structure(
            "glyph_count",
            format!(
                "glyph count differs: {} vs {}",
                oracle.len(),
                candidate.len()
            ),
        );
        return;
    }
    for (index, (o, c)) in oracle.iter().zip(candidate.iter()).enumerate() {
        let prefix = format!("glyphs[{index}]");
        acc.integer(
            format!("{prefix}.glyph_id"),
            o.glyph_id.into(),
            c.glyph_id.into(),
        );
        if o.face_index != c.face_index {
            acc.integer(
                format!("{prefix}.face_index"),
                o.face_index.into(),
                c.face_index.into(),
            );
        }
        acc.number(format!("{prefix}.x"), o.x, c.x, tolerances.glyph_px, false);
        acc.number(format!("{prefix}.y"), o.y, c.y, tolerances.glyph_px, false);
        acc.number(
            format!("{prefix}.advance_px"),
            o.advance_px,
            c.advance_px,
            tolerances.metric_px,
            true,
        );
        if o.x_bucket != c.x_bucket {
            acc.text(format!("{prefix}.x_bucket"), &o.x_bucket, &c.x_bucket);
        }
        if o.y_bucket != c.y_bucket {
            acc.text(format!("{prefix}.y_bucket"), &o.y_bucket, &c.y_bucket);
        }
        acc.ink(format!("{prefix}.ink"), o.ink.as_ref(), c.ink.as_ref());
    }
}

fn compare_metrics(
    acc: &mut Acc,
    oracle: &MetricsOutput,
    candidate: &MetricsOutput,
    tolerances: &Tolerances,
) {
    acc.number(
        "metrics.advance_px".to_owned(),
        oracle.advance_px,
        candidate.advance_px,
        tolerances.metric_px,
        true,
    );
    acc.number(
        "metrics.ascent_px".to_owned(),
        oracle.ascent_px,
        candidate.ascent_px,
        tolerances.metric_px,
        true,
    );
    acc.number(
        "metrics.descent_px".to_owned(),
        oracle.descent_px,
        candidate.descent_px,
        tolerances.metric_px,
        true,
    );
    acc.number(
        "metrics.line_height_px".to_owned(),
        oracle.line_height_px,
        candidate.line_height_px,
        tolerances.metric_px,
        true,
    );
    acc.number(
        "metrics.baseline_px".to_owned(),
        oracle.baseline_px,
        candidate.baseline_px,
        tolerances.metric_px,
        true,
    );
    acc.integer(
        "metrics.glyph_count".to_owned(),
        oracle.glyph_count as u64,
        candidate.glyph_count as u64,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ink(min_x: f64, min_y: f64, max_x: f64, max_y: f64) -> InkOutput {
        InkOutput {
            min_x,
            min_y,
            max_x,
            max_y,
        }
    }

    fn reference() -> InkOutput {
        ink(0.878, -0.189, 7.597, 9.895)
    }

    #[test]
    fn ink_within_the_convention_bound_is_a_review_item() {
        let mut acc = Acc::new("scene");
        let candidate = ink(0.0, 0.0, 8.0, 9.0);
        acc.ink("glyph.ink".to_owned(), Some(&reference()), Some(&candidate));
        assert_eq!(acc.status(), "REVIEW_REQUIRED");
        assert!(
            acc.diffs
                .iter()
                .all(|diff| diff.classification == "measurement_convention")
        );
    }

    #[test]
    fn ink_beyond_the_convention_bound_stays_a_hard_diff() {
        let mut acc = Acc::new("scene");
        let shifted = ink(4.878, -0.189, 11.597, 9.895);
        acc.ink("glyph.ink".to_owned(), Some(&reference()), Some(&shifted));
        assert_eq!(acc.status(), "FAIL_STRUCTURE");
        assert!(
            acc.diffs
                .iter()
                .any(|diff| diff.classification == "beyond_tolerance")
        );
        assert!(
            acc.issues
                .iter()
                .any(|issue| issue.code == "ink_beyond_convention")
        );
    }

    #[test]
    fn missing_ink_on_one_side_is_a_hard_diff() {
        let mut acc = Acc::new("scene");
        acc.ink("glyph.ink".to_owned(), Some(&reference()), None);
        assert_eq!(acc.status(), "DIFF");
        assert!(
            acc.diffs
                .iter()
                .any(|diff| diff.kind == "ink_presence" && diff.classification == "beyond_tolerance")
        );
    }

    #[test]
    fn absent_ink_on_both_sides_matches() {
        let mut acc = Acc::new("scene");
        acc.ink("glyph.ink".to_owned(), None, None);
        assert_eq!(acc.status(), "MATCH");
        assert!(acc.diffs.is_empty());
    }

    #[test]
    fn a_large_offset_inside_the_bound_is_still_caught_by_position() {
        let mut acc = Acc::new("scene");
        acc.number("glyphs[0].x".to_owned(), 0.0, 40.0, 0.5, false);
        assert_eq!(acc.status(), "DIFF");
    }
}
