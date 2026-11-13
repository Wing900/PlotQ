//! Neutral-input validation: schema, frozen configuration, scene and reject
//! shapes. This module owns the only copy of the input gates.

use std::collections::BTreeSet;

use crate::model::{AxisSpec, Frozen, Issue, Scene, SceneFile};

pub(crate) fn validate_scene_file(file: &SceneFile) -> Vec<Issue> {
    let mut issues = Vec::new();
    let mut location = String::from("scenes.json");

    if file.schema_version != crate::model::SCHEMA_VERSION {
        issues.push(Issue::error(
            "schema_version",
            location.clone(),
            format!("expected 1, got {}", file.schema_version),
        ));
    }
    if file.suite_id != crate::model::SUITE_ID {
        issues.push(Issue::error(
            "suite_id",
            location.clone(),
            format!("expected {}, got {}", crate::model::SUITE_ID, file.suite_id),
        ));
    }

    check_frozen(&file.frozen, &mut issues);

    let mut ids = BTreeSet::new();
    for scene in &file.scenes {
        location = format!("scenes[{}]", scene.id);
        if !ids.insert(scene.id.clone()) {
            issues.push(Issue::error(
                "duplicate_id",
                location.clone(),
                "scene id repeats",
            ));
        }
        check_scene_input(scene, &file.frozen, &location, &mut issues);
    }

    let mut base_ids: BTreeSet<&str> = file.scenes.iter().map(|s| s.id.as_str()).collect();
    for reject in &file.rejects {
        location = format!("rejects[{}]", reject.id);
        if !ids.insert(reject.id.clone()) {
            issues.push(Issue::error(
                "duplicate_id",
                location.clone(),
                "reject id repeats a scene or reject id",
            ));
        }
        if !known_reject_category(&reject.reject) {
            issues.push(Issue::error(
                "reject_category",
                location.clone(),
                format!("unknown reject category {}", reject.reject),
            ));
        }
        if !base_ids.contains(reject.base_scene_id.as_str()) {
            issues.push(Issue::error(
                "reject_base",
                location.clone(),
                format!("base scene {} is absent", reject.base_scene_id),
            ));
        }
        if reject.overrides.is_empty() {
            issues.push(Issue::error(
                "reject_overrides",
                location.clone(),
                "reject case has no overrides",
            ));
        }
        for (index, item) in reject.overrides.iter().enumerate() {
            if !valid_pointer(&item.path) {
                issues.push(Issue::error(
                    "reject_pointer",
                    format!("{location}.overrides[{index}]"),
                    format!("invalid JSON Pointer {}", item.path),
                ));
            }
        }
        base_ids.insert(reject.base_scene_id.as_str());
    }

    issues
}

fn check_frozen(frozen: &Frozen, issues: &mut Vec<Issue>) {
    let location = "scenes.json.frozen";
    expect_eq(
        &mut *issues,
        "frozen_display",
        location,
        &frozen.display_units,
        "physical_pixels",
    );
    expect_eq(
        &mut *issues,
        "frozen_origin",
        location,
        &frozen.origin,
        "bottom_left",
    );
    expect_eq(
        &mut *issues,
        "frozen_x_direction",
        location,
        &frozen.x_axis_direction,
        "right",
    );
    expect_eq(
        &mut *issues,
        "frozen_y_direction",
        location,
        &frozen.y_axis_direction,
        "up",
    );
    if frozen.device_pixel_ratio_applied {
        issues.push(Issue::error(
            "frozen_dpr",
            location,
            "device_pixel_ratio_applied must be false",
        ));
    }
    expect_eq(
        &mut *issues,
        "frozen_points",
        location,
        &frozen.points_to_pixels,
        "pt * dpi / 72, applied once at the display boundary",
    );
    expect_eq(
        &mut *issues,
        "frozen_rect",
        location,
        &frozen.axes_rect_convention,
        "[left_px, bottom_px, width_px, height_px]",
    );
    expect_set(
        &mut *issues,
        "frozen_spines",
        location,
        &frozen.spine_sides,
        &["bottom", "top", "left", "right"],
    );
    expect_eq(
        &mut *issues,
        "frozen_spine_position",
        location,
        &frozen.spine_position,
        "outward 0 pt",
    );
    expect_set(
        &mut *issues,
        "frozen_tick_sides",
        location,
        &frozen.major_tick_sides,
        &["bottom", "left"],
    );
    expect_set(
        &mut *issues,
        "frozen_label_sides",
        location,
        &frozen.major_label_sides,
        &["bottom", "left"],
    );
    expect_eq(
        &mut *issues,
        "frozen_minor",
        location,
        &frozen.minor_ticks,
        "disabled",
    );
    expect_eq(
        &mut *issues,
        "frozen_grid",
        location,
        &frozen.grid,
        "disabled",
    );

    if frozen.rcparams != crate::model::RcParams::expected() {
        issues.push(Issue::error(
            "frozen_rcparams",
            location,
            "rcparams do not match the frozen table in schema.md",
        ));
    }
    if frozen.locator.kind != "max_n"
        || frozen.locator.steps.is_some()
        || frozen.locator.integer
        || frozen.locator.symmetric
        || frozen.locator.prune != "none"
        || frozen.locator.min_n_ticks != 2
    {
        issues.push(Issue::error(
            "frozen_locator",
            location,
            "locator defaults do not match the frozen table",
        ));
    }
    if frozen.formatter.use_math_text || frozen.formatter.use_locale || frozen.formatter.usetex {
        issues.push(Issue::error(
            "frozen_formatter",
            location,
            "formatter must disable mathtext, locale and usetex",
        ));
    }
}

fn check_scene_input(scene: &Scene, frozen: &Frozen, location: &str, issues: &mut Vec<Issue>) {
    if scene.id.is_empty() {
        issues.push(Issue::error("scene_id", location, "empty scene id"));
    }
    let width = f64::from(scene.canvas.width_px);
    let height = f64::from(scene.canvas.height_px);
    if scene.canvas.width_px == 0 || scene.canvas.height_px == 0 {
        issues.push(Issue::error(
            "canvas_size",
            location,
            "canvas width and height must be positive",
        ));
    }
    if !scene.canvas.dpi.is_finite() || scene.canvas.dpi <= 0.0 {
        issues.push(Issue::error(
            "dpi",
            location,
            "dpi must be finite and positive",
        ));
    }
    let [left, bottom, rect_width, rect_height] = scene.axes_rect_px;
    if !left.is_finite()
        || !bottom.is_finite()
        || !rect_width.is_finite()
        || !rect_height.is_finite()
    {
        issues.push(Issue::error(
            "axes_rect_finite",
            location,
            "axes rect contains a non-finite value",
        ));
    } else {
        if rect_width <= 0.0 || rect_height <= 0.0 {
            issues.push(Issue::error(
                "axes_rect_size",
                location,
                "axes width and height must be positive",
            ));
        }
        if left < 0.0 || bottom < 0.0 || left + rect_width > width || bottom + rect_height > height
        {
            issues.push(Issue::error(
                "axes_rect_inside",
                location,
                "axes rect must lie inside the canvas",
            ));
        }
    }

    check_axis_input("x", &scene.x, frozen, location, issues);
    check_axis_input("y", &scene.y, frozen, location, issues);
}

fn check_axis_input(
    axis: &str,
    spec: &AxisSpec,
    frozen: &Frozen,
    location: &str,
    issues: &mut Vec<Issue>,
) {
    let axis_location = format!("{location}.{axis}");
    let [lo, hi] = spec.limits;
    if !lo.is_finite() || !hi.is_finite() {
        issues.push(Issue::error(
            "limit_finite",
            axis_location.clone(),
            "limits must be finite",
        ));
    } else if lo == hi {
        issues.push(Issue::error(
            "limit_span",
            axis_location.clone(),
            "limits must have a non-zero span",
        ));
    }
    if spec.locator.kind != "max_n" {
        issues.push(Issue::error(
            "locator_kind",
            axis_location.clone(),
            "first slice accepts only max_n",
        ));
    }
    if !spec.locator.matches_defaults(&frozen.locator) {
        issues.push(Issue::error(
            "locator_defaults",
            axis_location.clone(),
            "locator fields must match frozen defaults",
        ));
    }
    if spec.locator.nbins == 0 {
        issues.push(Issue::error(
            "nbins",
            axis_location.clone(),
            "nbins must be at least 1",
        ));
    }
    if spec.formatter.power_limits[0] > spec.formatter.power_limits[1] {
        issues.push(Issue::error(
            "power_limits",
            axis_location.clone(),
            "power_limits must be ordered",
        ));
    }
    if let crate::model::UseOffset::Fixed { value } = &spec.formatter.use_offset
        && !value.is_finite()
    {
        issues.push(Issue::error(
            "fixed_offset",
            axis_location.clone(),
            "fixed offset must be finite",
        ));
    }
    let tick = &spec.tick;
    if !matches!(tick.direction.as_str(), "in" | "out" | "inout") {
        issues.push(Issue::error(
            "tick_direction",
            axis_location.clone(),
            format!("invalid tick direction {}", tick.direction),
        ));
    }
    if !tick.length_pt.is_finite() || tick.length_pt < 0.0 {
        issues.push(Issue::error(
            "tick_length",
            axis_location.clone(),
            "length_pt must be finite and non-negative",
        ));
    }
    if !tick.width_pt.is_finite() || tick.width_pt < 0.0 {
        issues.push(Issue::error(
            "tick_width",
            axis_location.clone(),
            "width_pt must be finite and non-negative",
        ));
    }
    if !tick.pad_pt.is_finite() || tick.pad_pt < 0.0 {
        issues.push(Issue::error(
            "tick_pad",
            axis_location.clone(),
            "pad_pt must be finite and non-negative",
        ));
    }
    if !tick.labelsize_pt.is_finite() || tick.labelsize_pt <= 0.0 {
        issues.push(Issue::error(
            "labelsize",
            axis_location,
            "labelsize_pt must be finite and positive",
        ));
    }
}

fn expect_eq(issues: &mut Vec<Issue>, code: &str, location: &str, actual: &str, expected: &str) {
    if actual != expected {
        issues.push(Issue::error(
            code,
            location,
            format!("expected {expected}, got {actual}"),
        ));
    }
}

fn expect_set(
    issues: &mut Vec<Issue>,
    code: &str,
    location: &str,
    actual: &[String],
    expected: &[&str],
) {
    let actual: BTreeSet<&str> = actual.iter().map(String::as_str).collect();
    let expected: BTreeSet<&str> = expected.iter().copied().collect();
    if actual != expected {
        issues.push(Issue::error(
            code,
            location,
            format!("expected {expected:?}, got {actual:?}"),
        ));
    }
}

fn known_reject_category(category: &str) -> bool {
    matches!(
        category,
        "non_finite_limit"
            | "zero_span_limit"
            | "non_positive_canvas"
            | "non_finite_dpi"
            | "non_positive_dpi"
            | "non_finite_axes_rect"
            | "non_positive_axes_size"
            | "axes_outside_canvas"
            | "invalid_tick_direction"
            | "negative_tick_length"
            | "negative_tick_width"
            | "negative_tick_pad"
            | "non_positive_labelsize"
            | "zero_nbins"
    )
}

fn valid_pointer(path: &str) -> bool {
    if !path.starts_with('/') || path == "/" {
        return false;
    }
    path.split('/').skip(1).all(|segment| !segment.is_empty())
}
