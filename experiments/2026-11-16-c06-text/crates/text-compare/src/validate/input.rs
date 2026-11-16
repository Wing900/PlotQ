//! Neutral-input validation: schema, frozen configuration, scene and reject
//! shapes.

use std::collections::BTreeSet;

use crate::model::{Frozen, Issue, Scene, SceneFile, StyleSpec};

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
        check_scene_input(scene, &location, &mut issues);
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
        issues,
        "frozen_display",
        location,
        &frozen.display_units,
        "physical_pixels",
    );
    expect_eq(
        issues,
        "frozen_origin",
        location,
        &frozen.origin,
        "bottom_left",
    );
    expect_eq(
        issues,
        "frozen_label_path",
        location,
        &frozen.label_path,
        "single_line",
    );
    expect_eq(
        issues,
        "frozen_points",
        location,
        &frozen.points_to_pixels,
        "pt * dpi / 72, applied once",
    );
    if frozen.device_pixel_ratio_applied {
        issues.push(Issue::error(
            "frozen_dpr",
            location,
            "device_pixel_ratio_applied must be false",
        ));
    }
    if frozen.rcparams != crate::model::RcParams::expected() {
        issues.push(Issue::error(
            "frozen_rcparams",
            location,
            "rcparams do not match the frozen table in schema.md",
        ));
    }
    if frozen.font_manifest_sha256.len() != 64
        || !frozen
            .font_manifest_sha256
            .bytes()
            .all(|b| b.is_ascii_hexdigit())
    {
        issues.push(Issue::error(
            "frozen_manifest_sha",
            location,
            "font_manifest_sha256 must be 64 hex characters",
        ));
    }
    if frozen.font_manifest_path.trim().is_empty() {
        issues.push(Issue::error(
            "frozen_manifest_path",
            location,
            "font_manifest_path must be non-empty",
        ));
    }
    if frozen.font_dir.trim().is_empty() {
        issues.push(Issue::error(
            "frozen_font_dir",
            location,
            "font_dir must be non-empty",
        ));
    }
}

fn check_scene_input(scene: &Scene, location: &str, issues: &mut Vec<Issue>) {
    if scene.id.is_empty() {
        issues.push(Issue::error("scene_id", location, "empty scene id"));
    }
    if scene.text.contains('\n') || scene.text.contains('\r') {
        issues.push(Issue::error(
            "scene_text_multiline",
            location,
            "scene text must be single-line",
        ));
    }
    check_style(&scene.style, location, issues);
}

fn check_style(style: &StyleSpec, location: &str, issues: &mut Vec<Issue>) {
    if !style.font_size_pt.is_finite() || style.font_size_pt <= 0.0 {
        issues.push(Issue::error(
            "font_size",
            format!("{location}.style"),
            "font_size_pt must be finite and positive",
        ));
    }
    if !style.dpi.is_finite() || style.dpi <= 0.0 {
        issues.push(Issue::error(
            "dpi",
            format!("{location}.style"),
            "dpi must be finite and positive",
        ));
    }
    if style.weight == 0 {
        issues.push(Issue::error(
            "weight",
            format!("{location}.style"),
            "weight must be positive",
        ));
    }
    if let crate::model::WrapSpec::Width { width_px } = &style.wrap
        && (!width_px.is_finite() || *width_px <= 0.0)
    {
        issues.push(Issue::error(
            "wrap_width",
            format!("{location}.style"),
            "wrap width_px must be finite and positive",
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

fn known_reject_category(category: &str) -> bool {
    matches!(
        category,
        "invalid_font_size"
            | "invalid_wrap_width"
            | "multiline_text"
            | "missing_glyph"
            | "invalid_manifest"
            | "font_unreadable"
            | "font_hash_mismatch"
            | "font_face_missing"
            | "cache_capacity"
            | "raster_budget"
            | "unknown_glyph"
    )
}

fn valid_pointer(path: &str) -> bool {
    if !path.starts_with('/') || path == "/" {
        return false;
    }
    path.split('/').skip(1).all(|segment| !segment.is_empty())
}
