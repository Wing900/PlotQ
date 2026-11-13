//! Pairwise comparison of the official oracle and the candidate output.
//! Semantic values, label text and display geometry are reported separately.

use serde_json::{Value, json};

use crate::model::{
    AxisOutput, CandidateFile, Issue, OracleFile, SceneFile, SceneOutput, Severity, TickOutput,
};
use crate::report::{Diff, SceneReport, Summary};

#[derive(Debug, Clone, Copy)]
pub(crate) struct Tolerances {
    pub(crate) geometry_px: f64,
    pub(crate) data_ulps: u64,
}

impl Default for Tolerances {
    fn default() -> Self {
        Self {
            geometry_px: 1e-6,
            data_ulps: 0,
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
        let oracle_scene = oracle.scenes.iter().find(|scene| scene.id == input.id);
        let candidate_scene = candidate.scenes.iter().find(|scene| scene.id == input.id);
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
        if acc.max_geometry_error_px > summary.max_geometry_error_px {
            summary.max_geometry_error_px = acc.max_geometry_error_px;
        }
        reports.push(SceneReport {
            id: input.id.clone(),
            status: status.to_owned(),
            diffs: acc.diffs,
            max_geometry_error_px: acc.max_geometry_error_px,
            max_label_anchor_error_px: acc.max_label_anchor_error_px,
            issues: acc.issues,
        });
    }

    (reports, summary)
}

struct Acc {
    scene_id: String,
    diffs: Vec<Diff>,
    issues: Vec<Issue>,
    max_geometry_error_px: f64,
    max_label_anchor_error_px: f64,
    not_run: bool,
}

impl Acc {
    fn new(scene_id: &str) -> Self {
        Self {
            scene_id: scene_id.to_owned(),
            diffs: Vec::new(),
            issues: Vec::new(),
            max_geometry_error_px: 0.0,
            max_label_anchor_error_px: 0.0,
            not_run: false,
        }
    }

    fn structure(&mut self, code: &str, message: String) {
        self.issues.push(Issue::error(
            code,
            format!("scene[{}]", self.scene_id),
            message,
        ));
    }

    fn not_run(&mut self, message: String) {
        self.not_run = true;
        self.issues.push(Issue::warning(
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
        ulp_delta: Option<u64>,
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
            ulp_delta,
            classification: classification.to_owned(),
        });
    }

    fn number(&mut self, field: String, oracle: f64, candidate: f64, tolerance: &Tolerances) {
        if !oracle.is_finite() || !candidate.is_finite() {
            self.structure("non_finite_value", format!("{field} is not finite"));
            return;
        }
        let ulp = ulp_distance(oracle, candidate);
        if ulp == 0 {
            return;
        }
        let within = ulp <= tolerance.data_ulps;
        self.push(
            field,
            "data_value",
            "ulp",
            json!(oracle),
            json!(candidate),
            Some((oracle - candidate).abs()),
            Some(tolerance.data_ulps as f64),
            Some(ulp),
            if within {
                "within_tolerance"
            } else {
                "beyond_tolerance"
            },
        );
    }

    fn integer(&mut self, field: String, oracle: i64, candidate: i64) {
        if oracle == candidate {
            return;
        }
        self.push(
            field,
            "data_value",
            "integer",
            json!(oracle),
            json!(candidate),
            Some((oracle - candidate).unsigned_abs() as f64),
            None,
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
            None,
            "beyond_tolerance",
        );
    }

    fn point(
        &mut self,
        field: String,
        oracle: &[f64; 2],
        candidate: &[f64; 2],
        tolerance: f64,
        label_anchor: bool,
    ) {
        let error = point_error(oracle, candidate);
        if label_anchor {
            self.max_label_anchor_error_px = self.max_label_anchor_error_px.max(error);
        } else {
            self.max_geometry_error_px = self.max_geometry_error_px.max(error);
        }
        if error > tolerance {
            self.push(
                field,
                "geometry_point",
                "px",
                json!([oracle[0], oracle[1]]),
                json!([candidate[0], candidate[1]]),
                Some(error),
                Some(tolerance),
                None,
                "beyond_tolerance",
            );
        }
    }

    fn segment(
        &mut self,
        field: String,
        oracle: &[[f64; 2]],
        candidate: &[[f64; 2]],
        tolerance: f64,
    ) {
        let Some((error, direct)) = segment_error(oracle, candidate) else {
            self.structure(
                "segment_dimension",
                format!("{field} does not contain exactly two endpoints"),
            );
            return;
        };
        self.max_geometry_error_px = self.max_geometry_error_px.max(error);
        if error > tolerance {
            self.push(
                field,
                if direct {
                    "geometry_segment"
                } else {
                    "geometry_segment_reversed"
                },
                "px",
                json!(oracle),
                json!(candidate),
                Some(error),
                Some(tolerance),
                None,
                "beyond_tolerance",
            );
        }
    }
}

fn compare_scene(
    acc: &mut Acc,
    oracle: &SceneOutput,
    candidate: &SceneOutput,
    tolerances: &Tolerances,
) {
    if let (Some(o), Some(c)) = (oracle.canvas_px, candidate.canvas_px) {
        for (index, (a, b)) in o.iter().zip(c.iter()).enumerate() {
            acc.number(format!("canvas_px[{index}]"), *a, *b, tolerances);
        }
    } else {
        acc.structure("canvas_px", "canvas_px is missing".to_owned());
    }
    if let (Some(o), Some(c)) = (oracle.dpi, candidate.dpi) {
        acc.number("dpi".to_owned(), o, c, tolerances);
    } else {
        acc.structure("dpi", "dpi is missing".to_owned());
    }

    compare_array4(
        acc,
        "figure_bbox_px",
        oracle.figure_bbox_px,
        candidate.figure_bbox_px,
        tolerances,
        true,
    );
    compare_array4(
        acc,
        "axes_rect_requested_px",
        oracle.axes_rect_requested_px,
        candidate.axes_rect_requested_px,
        tolerances,
        false,
    );
    compare_array4(
        acc,
        "axes_rect_actual_px",
        oracle.axes_rect_actual_px,
        candidate.axes_rect_actual_px,
        tolerances,
        true,
    );
    compare_array4(
        acc,
        "axes_bbox_px",
        oracle.axes_bbox_px,
        candidate.axes_bbox_px,
        tolerances,
        true,
    );

    match (&oracle.spines, &candidate.spines) {
        (Some(o), Some(c)) => {
            for side in ["bottom", "top", "left", "right"] {
                match (o.get(side), c.get(side)) {
                    (Some(os), Some(cs)) => {
                        acc.flag(format!("spines.{side}.visible"), os.visible, cs.visible);
                        acc.text(
                            format!("spines.{side}.position.kind"),
                            &os.position.kind,
                            &cs.position.kind,
                        );
                        acc.number(
                            format!("spines.{side}.position.amount_pt"),
                            os.position.amount_pt,
                            cs.position.amount_pt,
                            tolerances,
                        );
                        acc.segment(
                            format!("spines.{side}.endpoints_px"),
                            &os.endpoints_px,
                            &cs.endpoints_px,
                            tolerances.geometry_px,
                        );
                    }
                    (None, _) => {
                        acc.structure("spine_missing", format!("oracle {side} spine is missing"))
                    }
                    (_, None) => acc.structure(
                        "spine_missing",
                        format!("candidate {side} spine is missing"),
                    ),
                }
            }
        }
        _ => acc.structure("spines", "spines are missing".to_owned()),
    }

    match (&oracle.x, &oracle.y, &candidate.x, &candidate.y) {
        (Some(ox), Some(oy), Some(cx), Some(cy)) => {
            compare_axis(acc, "x", ox, cx, tolerances);
            compare_axis(acc, "y", oy, cy, tolerances);
        }
        _ => acc.structure("axes", "x or y axis output is missing".to_owned()),
    }
}

fn compare_axis(
    acc: &mut Acc,
    name: &str,
    oracle: &AxisOutput,
    candidate: &AxisOutput,
    tolerances: &Tolerances,
) {
    if oracle.axis != candidate.axis {
        acc.structure(
            "axis_name",
            format!("{name} axis name differs between outputs"),
        );
    }
    for (index, (a, b)) in oracle
        .requested_limits
        .iter()
        .zip(candidate.requested_limits.iter())
        .enumerate()
    {
        acc.number(
            format!("{name}.requested_limits[{index}]"),
            *a,
            *b,
            tolerances,
        );
    }
    for (index, (a, b)) in oracle
        .effective_limits
        .iter()
        .zip(candidate.effective_limits.iter())
        .enumerate()
    {
        acc.number(
            format!("{name}.effective_limits[{index}]"),
            *a,
            *b,
            tolerances,
        );
    }

    if oracle.locator != candidate.locator {
        acc.structure("locator_echo", format!("{name}.locator differs"));
    }
    if oracle.tick_style != candidate.tick_style {
        acc.structure("tick_style_echo", format!("{name}.tick_style differs"));
    }
    if oracle.formatter.use_offset != candidate.formatter.use_offset
        || oracle.formatter.scientific != candidate.formatter.scientific
        || oracle.formatter.power_limits != candidate.formatter.power_limits
        || oracle.formatter.offset_threshold != candidate.formatter.offset_threshold
    {
        acc.structure("formatter_echo", format!("{name}.formatter config differs"));
    }

    acc.text(
        format!("{name}.formatter.offset"),
        &oracle.formatter.offset,
        &candidate.formatter.offset,
    );
    acc.number(
        format!("{name}.formatter.offset_value"),
        oracle.formatter.offset_value,
        candidate.formatter.offset_value,
        tolerances,
    );
    acc.integer(
        format!("{name}.formatter.order_of_magnitude"),
        i64::from(oracle.formatter.order_of_magnitude),
        i64::from(candidate.formatter.order_of_magnitude),
    );

    if oracle.ticks.len() != candidate.ticks.len() {
        acc.structure(
            "tick_count",
            format!(
                "{name}.ticks length differs: {} vs {}",
                oracle.ticks.len(),
                candidate.ticks.len()
            ),
        );
        return;
    }

    for (index, (o, c)) in oracle.ticks.iter().zip(candidate.ticks.iter()).enumerate() {
        compare_tick(acc, name, index, o, c, tolerances);
    }
}

fn compare_tick(
    acc: &mut Acc,
    axis: &str,
    index: usize,
    oracle: &TickOutput,
    candidate: &TickOutput,
    tolerances: &Tolerances,
) {
    let prefix = format!("{axis}.ticks[{index}]");
    acc.number(
        format!("{prefix}.loc"),
        oracle.loc,
        candidate.loc,
        tolerances,
    );
    acc.flag(format!("{prefix}.drawn"), oracle.drawn, candidate.drawn);
    acc.flag(
        format!("{prefix}.tick1_visible"),
        oracle.tick1_visible,
        candidate.tick1_visible,
    );
    acc.flag(
        format!("{prefix}.label1_visible"),
        oracle.label1_visible,
        candidate.label1_visible,
    );

    if oracle.drawn != candidate.drawn {
        return;
    }
    if !oracle.drawn {
        return;
    }

    if let (Some(o), Some(c)) = (oracle.anchor_px, candidate.anchor_px) {
        acc.point(
            format!("{prefix}.anchor_px"),
            &o,
            &c,
            tolerances.geometry_px,
            false,
        );
    } else {
        acc.structure("tick_anchor", format!("{prefix}.anchor_px is missing"));
    }
    match (&oracle.segment_px, &candidate.segment_px) {
        (Some(o), Some(c)) => {
            acc.segment(format!("{prefix}.segment_px"), o, c, tolerances.geometry_px)
        }
        _ => acc.structure("tick_segment", format!("{prefix}.segment_px is missing")),
    }
    match (&oracle.label_text, &candidate.label_text) {
        (Some(o), Some(c)) => acc.text(format!("{prefix}.label_text"), o, c),
        _ => acc.structure("label_text", format!("{prefix}.label_text is missing")),
    }
    if let (Some(o), Some(c)) = (oracle.label_anchor_px, candidate.label_anchor_px) {
        acc.point(
            format!("{prefix}.label_anchor_px"),
            &o,
            &c,
            tolerances.geometry_px,
            true,
        );
    } else {
        acc.structure(
            "label_anchor",
            format!("{prefix}.label_anchor_px is missing"),
        );
    }
    if let (Some(o), Some(c)) = (&oracle.label_ha, &candidate.label_ha) {
        acc.text(format!("{prefix}.label_ha"), o, c);
    } else {
        acc.structure("label_ha", format!("{prefix}.label_ha is missing"));
    }
    if let (Some(o), Some(c)) = (&oracle.label_va, &candidate.label_va) {
        acc.text(format!("{prefix}.label_va"), o, c);
    } else {
        acc.structure("label_va", format!("{prefix}.label_va is missing"));
    }
}

fn compare_array4(
    acc: &mut Acc,
    field: &str,
    oracle: Option<[f64; 4]>,
    candidate: Option<[f64; 4]>,
    tolerances: &Tolerances,
    geometry: bool,
) {
    match (oracle, candidate) {
        (Some(o), Some(c)) => {
            for (index, (a, b)) in o.iter().zip(c.iter()).enumerate() {
                if geometry {
                    acc.point(
                        format!("{field}[{index}]"),
                        &[*a, 0.0],
                        &[*b, 0.0],
                        tolerances.geometry_px,
                        false,
                    );
                } else {
                    acc.number(format!("{field}[{index}]"), *a, *b, tolerances);
                }
            }
        }
        _ => acc.structure("array4", format!("{field} is missing")),
    }
}

fn point_error(a: &[f64; 2], b: &[f64; 2]) -> f64 {
    (a[0] - b[0]).abs().max((a[1] - b[1]).abs())
}

fn segment_error(oracle: &[[f64; 2]], candidate: &[[f64; 2]]) -> Option<(f64, bool)> {
    if oracle.len() != 2 || candidate.len() != 2 {
        return None;
    }
    let direct = point_error(&oracle[0], &candidate[0]).max(point_error(&oracle[1], &candidate[1]));
    let reversed =
        point_error(&oracle[0], &candidate[1]).max(point_error(&oracle[1], &candidate[0]));
    if direct <= reversed {
        Some((direct, true))
    } else {
        Some((reversed, false))
    }
}

fn ordered_bits(value: f64) -> u64 {
    let bits = value.to_bits();
    if bits & (1u64 << 63) != 0 {
        !bits
    } else {
        bits | (1u64 << 63)
    }
}

fn ulp_distance(a: f64, b: f64) -> u64 {
    if a == b {
        0
    } else {
        ordered_bits(a).abs_diff(ordered_bits(b))
    }
}
