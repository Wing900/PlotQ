//! Identity and version gates for oracle and candidate files.

use std::collections::{BTreeMap, BTreeSet};

use crate::model::{CandidateFile, CandidateIdentity, Issue, OracleFile, Provenance, SceneFile};

use super::output::check_scene_output;

/// Product files the adapter manifest covers.
const PRODUCT_SOURCE_FILES: [&str; 11] = [
    "src-core/plotq-core/Cargo.toml",
    "src-core/plotq-core/src/lib.rs",
    "src-core/plotq-core/src/text/mod.rs",
    "src-core/plotq-core/src/text/types.rs",
    "src-core/plotq-core/src/text/service.rs",
    "src-core/plotq-core/src/text/glyph.rs",
    "src-core/plotq-core/src/text/metrics.rs",
    "src-core/plotq-core/src/text/cache.rs",
    "src-core/plotq-core/src/text/fonts.rs",
    "src-core/plotq-core/src/text/raster.rs",
    "src-core/plotq-core/src/text/error.rs",
];

/// Manifest scope the adapter must declare.
const MANIFEST_SCOPE: &str = "c06_executed_subset";

pub(crate) fn validate_oracle(file: &OracleFile, scenes: &SceneFile) -> Vec<Issue> {
    let mut issues = Vec::new();
    if file.schema_version != crate::model::SCHEMA_VERSION {
        issues.push(Issue::error(
            "oracle_schema_version",
            "oracle",
            format!("expected 1, got {}", file.schema_version),
        ));
    }
    if file.suite_id != crate::model::SUITE_ID {
        issues.push(Issue::error(
            "oracle_suite",
            "oracle.suite_id",
            format!("expected {}, got {}", crate::model::SUITE_ID, file.suite_id),
        ));
    }
    if file.generated_by != "official-text-oracle" {
        issues.push(Issue::error(
            "oracle_generated_by",
            "oracle.generated_by",
            format!("unexpected generator {}", file.generated_by),
        ));
    }

    let identity = &file.identity;
    if !is_hex_64(&identity.scenes_sha256) {
        issues.push(Issue::error(
            "oracle_scenes_sha",
            "oracle.identity.scenes_sha256",
            "expected 64 hex characters",
        ));
    }
    if !is_hex_64(&identity.manifest_sha256) {
        issues.push(Issue::error(
            "oracle_manifest_sha",
            "oracle.identity.manifest_sha256",
            "expected 64 hex characters",
        ));
    }
    if identity.reference.matplotlib_version != "3.11.2" {
        issues.push(Issue::error(
            "oracle_matplotlib_version",
            "oracle.identity.reference.matplotlib_version",
            "expected locked Matplotlib 3.11.2",
        ));
    }
    if identity.reference.backend != "Agg" {
        issues.push(Issue::error(
            "oracle_backend",
            "oracle.identity.reference.backend",
            "expected Agg backend",
        ));
    }
    for (name, value) in [
        ("python", &identity.reference.python),
        ("python_executable", &identity.reference.python_executable),
        ("matplotlib_file", &identity.reference.matplotlib_file),
        ("numpy_version", &identity.reference.numpy_version),
        ("freetype_version", &identity.reference.freetype_version),
        (
            "freetype_build_type",
            &identity.reference.freetype_build_type,
        ),
    ] {
        if value.trim().is_empty() {
            issues.push(Issue::error(
                "oracle_reference_field",
                format!("oracle.identity.reference.{name}"),
                "must be non-empty",
            ));
        }
    }
    if identity.font.resolved_file.trim().is_empty()
        || !is_hex_64(&identity.font.resolved_file_sha256)
    {
        issues.push(Issue::error(
            "oracle_font",
            "oracle.identity.font",
            "resolved font path and SHA-256 are required",
        ));
    }
    if identity.rcparams != scenes.frozen.rcparams {
        issues.push(Issue::error(
            "oracle_rcparams",
            "oracle.identity.rcparams",
            "rcparams differ from frozen input",
        ));
    }
    check_units(&identity.units, "oracle.identity.units", &mut issues);

    let expected_rejects: BTreeSet<&str> = scenes.rejects.iter().map(|r| r.id.as_str()).collect();
    let skipped: BTreeSet<&str> = file.skipped_rejects.iter().map(String::as_str).collect();
    if expected_rejects != skipped {
        issues.push(Issue::error(
            "oracle_skipped_rejects",
            "oracle.skipped_rejects",
            "must list every reject id exactly once",
        ));
    }

    let solved_ids: BTreeSet<&str> = scenes.scenes.iter().map(|s| s.id.as_str()).collect();
    let oracle_ids: BTreeSet<&str> = file.scenes.iter().map(|s| s.id.as_str()).collect();
    if solved_ids != oracle_ids {
        issues.push(Issue::error(
            "oracle_scene_ids",
            "oracle.scenes",
            "scene ids differ from scenes.json",
        ));
    }

    for output in &file.scenes {
        let Some(input) = scenes.scenes.iter().find(|s| s.id == output.id) else {
            continue;
        };
        check_scene_output(
            output,
            input,
            &format!("oracle.scenes[{}]", output.id),
            &mut issues,
        );
    }

    issues
}

pub(crate) fn validate_candidate(file: &CandidateFile, scenes: &SceneFile) -> Vec<Issue> {
    let mut issues = Vec::new();
    if file.schema_version != crate::model::SCHEMA_VERSION {
        issues.push(Issue::error(
            "candidate_schema_version",
            "candidate",
            format!("expected 1, got {}", file.schema_version),
        ));
    }
    if file.suite_id != crate::model::SUITE_ID {
        issues.push(Issue::error(
            "candidate_suite",
            "candidate.suite_id",
            format!("expected {}, got {}", crate::model::SUITE_ID, file.suite_id),
        ));
    }
    if file.generated_by != "gx-text-candidate-adapter" {
        issues.push(Issue::warning(
            "candidate_generated_by",
            "candidate.generated_by",
            format!("unexpected generator {}", file.generated_by),
        ));
    }
    if !is_hex_64(&file.identity.scenes_sha256) {
        issues.push(Issue::error(
            "candidate_scenes_sha",
            "candidate.identity.scenes_sha256",
            "expected 64 hex characters",
        ));
    }
    if !is_hex_64(&file.identity.manifest_sha256) {
        issues.push(Issue::error(
            "candidate_manifest_sha",
            "candidate.identity.manifest_sha256",
            "expected 64 hex characters",
        ));
    }
    if file.identity.implementation.name.trim().is_empty()
        || file.identity.implementation.revision.trim().is_empty()
    {
        issues.push(Issue::error(
            "candidate_implementation",
            "candidate.identity.implementation",
            "name and revision must be non-empty",
        ));
    }
    let product = &file.identity.product;
    if product.name.trim().is_empty()
        || product.version.trim().is_empty()
        || product.source_files_sha256.is_empty()
    {
        issues.push(Issue::error(
            "candidate_product_identity",
            "candidate.identity.product",
            "product name, version and source file hashes are required",
        ));
    }
    for (name, value) in &product.source_files_sha256 {
        if !is_hex_64(value) {
            issues.push(Issue::error(
                "candidate_product_source_sha",
                format!("candidate.identity.product.source_files_sha256.{name}"),
                "expected 64 hex characters",
            ));
        }
    }
    let adapter = &file.identity.adapter;
    if adapter.name.trim().is_empty() || adapter.version.trim().is_empty() {
        issues.push(Issue::error(
            "candidate_adapter_identity",
            "candidate.identity.adapter",
            "adapter name and version must be non-empty",
        ));
    }
    if !is_hex_64(&adapter.source_sha256) {
        issues.push(Issue::error(
            "candidate_adapter_source_sha",
            "candidate.identity.adapter.source_sha256",
            "expected 64 hex characters",
        ));
    }
    if !is_hex_64(&file.identity.lock_sha256) {
        issues.push(Issue::error(
            "candidate_lock_sha",
            "candidate.identity.lock_sha256",
            "expected 64 hex characters",
        ));
    }
    check_candidate_provenance(&file.identity, &mut issues);
    let checks = &file.identity.runtime_checks;
    if checks.measured_labels as usize != file.scenes.len()
        || checks.rejections as usize != file.rejections.len()
        || checks.measured_labels as usize != scenes.scenes.len()
        || checks.rejections as usize != scenes.rejects.len()
    {
        issues.push(Issue::error(
            "candidate_run_counts",
            "candidate.identity.runtime_checks",
            "measured label and rejection counts must match the input and output",
        ));
    }
    check_units(
        &file.identity.units,
        "candidate.identity.units",
        &mut issues,
    );

    let solved_ids: BTreeSet<&str> = scenes.scenes.iter().map(|s| s.id.as_str()).collect();
    let candidate_ids: BTreeSet<&str> = file.scenes.iter().map(|s| s.id.as_str()).collect();
    if solved_ids != candidate_ids {
        issues.push(Issue::error(
            "candidate_scene_ids",
            "candidate.scenes",
            "scene ids differ from scenes.json",
        ));
    }

    let expected_rejects: BTreeSet<&str> = scenes.rejects.iter().map(|r| r.id.as_str()).collect();
    let candidate_rejects: BTreeSet<&str> = file.rejections.iter().map(|r| r.id.as_str()).collect();
    if expected_rejects != candidate_rejects {
        issues.push(Issue::error(
            "candidate_rejections",
            "candidate.rejections",
            "must list every reject id exactly once",
        ));
    }
    for rejection in &file.rejections {
        let Some(expected) = scenes.rejects.iter().find(|r| r.id == rejection.id) else {
            continue;
        };
        if rejection.category != expected.reject {
            issues.push(Issue::error(
                "candidate_reject_category",
                format!("candidate.rejections[{}]", rejection.id),
                format!(
                    "expected category {}, got {}",
                    expected.reject, rejection.category
                ),
            ));
        }
    }

    for output in &file.scenes {
        let Some(input) = scenes.scenes.iter().find(|s| s.id == output.id) else {
            continue;
        };
        check_scene_output(
            output,
            input,
            &format!("candidate.scenes[{}]", output.id),
            &mut issues,
        );
    }

    issues
}

fn check_candidate_provenance(identity: &CandidateIdentity, issues: &mut Vec<Issue>) {
    if identity.product.manifest_scope != MANIFEST_SCOPE {
        issues.push(Issue::error(
            "candidate_manifest_scope",
            "candidate.identity.product.manifest_scope",
            format!(
                "expected {MANIFEST_SCOPE}, got {}",
                identity.product.manifest_scope
            ),
        ));
    }

    let names: BTreeSet<&str> = identity
        .product
        .source_files_sha256
        .keys()
        .map(String::as_str)
        .collect();
    let expected: BTreeSet<&str> = PRODUCT_SOURCE_FILES.iter().copied().collect();
    if names != expected {
        let missing: Vec<&str> = expected.difference(&names).copied().collect();
        let extra: Vec<&str> = names.difference(&expected).copied().collect();
        issues.push(Issue::error(
            "candidate_product_manifest",
            "candidate.identity.product.source_files_sha256",
            format!(
                "manifest must list exactly the {} C06 product files; missing [{}]; extra [{}]",
                PRODUCT_SOURCE_FILES.len(),
                missing.join(", "),
                extra.join(", ")
            ),
        ));
    }

    for (name, pair) in provenance_pairs(&identity.provenance) {
        let location = format!("candidate.identity.provenance.{name}");
        if !is_hex_64(&pair.before) || !is_hex_64(&pair.after) {
            issues.push(Issue::error(
                "candidate_provenance_fields",
                &location,
                "before and after must be 64 hex characters",
            ));
        }
        if pair.changed {
            issues.push(Issue::error(
                "candidate_provenance_changed",
                format!("{location}.changed"),
                "a written candidate must not report a changed capture",
            ));
        }
        if pair.before != pair.after {
            issues.push(Issue::error(
                "candidate_provenance_changed",
                &location,
                "before and after captures differ",
            ));
        }
    }

    let provenance = &identity.provenance;
    if provenance.input_sha256.before != identity.scenes_sha256 {
        issues.push(Issue::error(
            "candidate_provenance_input",
            "candidate.identity.provenance.input_sha256",
            "input capture must equal identity.scenes_sha256",
        ));
    }
    if provenance.lock_sha256.before != identity.lock_sha256 {
        issues.push(Issue::error(
            "candidate_provenance_lock",
            "candidate.identity.provenance.lock_sha256",
            "lock capture must equal identity.lock_sha256",
        ));
    }
    if provenance.product_sha256.before != manifest_digest(&identity.product.source_files_sha256) {
        issues.push(Issue::error(
            "candidate_provenance_product",
            "candidate.identity.provenance.product_sha256",
            "product capture must equal the manifest digest of source_files_sha256",
        ));
    }
    if provenance.adapter_sha256.before != identity.adapter.source_sha256 {
        issues.push(Issue::error(
            "candidate_provenance_adapter",
            "candidate.identity.provenance.adapter_sha256",
            "adapter capture must equal adapter.source_sha256",
        ));
    }
    if provenance.manifest_sha256.before != identity.manifest_sha256 {
        issues.push(Issue::error(
            "candidate_provenance_manifest",
            "candidate.identity.provenance.manifest_sha256",
            "manifest capture must equal identity.manifest_sha256",
        ));
    }
    if !is_hex_64(&identity.executable_sha256)
        || identity.executable_sha256 != executable_digest(provenance)
    {
        issues.push(Issue::error(
            "candidate_executable_sha",
            "candidate.identity.executable_sha256",
            "executable digest must be 64 hex characters and match the provenance captures",
        ));
    }
}

fn provenance_pairs(provenance: &Provenance) -> [(&'static str, &crate::model::ProvenancePair); 5] {
    [
        ("product_sha256", &provenance.product_sha256),
        ("adapter_sha256", &provenance.adapter_sha256),
        ("input_sha256", &provenance.input_sha256),
        ("lock_sha256", &provenance.lock_sha256),
        ("manifest_sha256", &provenance.manifest_sha256),
    ]
}

fn manifest_digest(entries: &BTreeMap<String, String>) -> String {
    let mut buffer = String::new();
    for (name, digest) in entries {
        buffer.push_str(name);
        buffer.push('=');
        buffer.push_str(digest);
        buffer.push('\n');
    }
    crate::hash::sha256_hex(buffer.as_bytes())
}

fn executable_digest(provenance: &Provenance) -> String {
    let material = format!(
        "product={}\nadapter={}\nlock={}\nmanifest={}\n",
        provenance.product_sha256.before,
        provenance.adapter_sha256.before,
        provenance.lock_sha256.before,
        provenance.manifest_sha256.before,
    );
    crate::hash::sha256_hex(material.as_bytes())
}

fn check_units(units: &BTreeMap<String, String>, location: &str, issues: &mut Vec<Issue>) {
    for (key, expected) in [
        ("display", "physical_pixels_bottom_left_y_up"),
        ("points", "pt*dpi/72"),
    ] {
        match units.get(key) {
            Some(value) if value == expected => {}
            Some(value) => issues.push(Issue::error(
                "units",
                format!("{location}.{key}"),
                format!("expected {expected}, got {value}"),
            )),
            None => issues.push(Issue::error(
                "units",
                format!("{location}.{key}"),
                "unit declaration is missing",
            )),
        }
    }
}

fn is_hex_64(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}
