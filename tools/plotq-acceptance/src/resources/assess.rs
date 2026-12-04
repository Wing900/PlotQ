//! Re-derive lifecycle invariants from already collected records.
use super::scenarios::check_scenarios;
use super::{
    Envelope, FrozenProbe, PHASES, ProbeResult, ProbeSpec, ResourceBudget, Verdict, valid_sha256,
    validate_spec,
};

/// Derive the verdict from already-loaded evidence.
///
/// `envelope` is `None` when the harness never wrote one, which means the probe
/// was not executed for this source and standard. `spec_sha256` is the hash of
/// the spec bytes the caller actually read; it must match both the frozen probe
/// identity and the result's own claim. `expected_lock_sha256` is hashed from
/// the current lockfile by the caller, never taken from the result or envelope.
#[allow(clippy::too_many_arguments)]
pub fn assess(
    frozen: &FrozenProbe,
    budget: ResourceBudget,
    envelope: Option<&Envelope>,
    spec: &ProbeSpec,
    spec_sha256: &str,
    result_sha256: &str,
    result: Option<&ProbeResult>,
    standard_sha256: &str,
    source_sha256: &str,
    expected_lock_sha256: &str,
) -> (Verdict, Vec<String>) {
    if let Err(error) = validate_spec(spec) {
        return (Verdict::Fail, vec![format!("invalid probe spec: {error}")]);
    }
    if !valid_sha256(spec_sha256) || spec_sha256 != frozen.spec_sha256 {
        return (
            Verdict::Fail,
            vec![format!(
                "probe spec hash {spec_sha256} does not match the frozen identity {}",
                frozen.spec_sha256
            )],
        );
    }
    let object_count = spec.paths.len() + spec.lines.len();
    if object_count != frozen.path_count as usize || spec.rounds != frozen.rounds {
        return (
            Verdict::Fail,
            vec![format!(
                "probe spec declares {object_count} objects and {} rounds, frozen identity requires {} and {}",
                spec.rounds, frozen.path_count, frozen.rounds
            )],
        );
    }
    let Some(envelope) = envelope else {
        return (
            Verdict::NotRun,
            vec!["No resource probe envelope for the current source and standard".into()],
        );
    };
    let Some(result) = result else {
        return (
            Verdict::NotRun,
            vec!["Resource probe envelope exists without a read result".into()],
        );
    };
    if !valid_sha256(expected_lock_sha256) {
        return (
            Verdict::Fail,
            vec!["The caller did not supply a valid current lockfile hash".into()],
        );
    }
    if envelope.schema_version != 1 && envelope.schema_version != 2 {
        return (
            Verdict::Fail,
            vec!["Malformed resource evidence identity".into()],
        );
    }
    if !valid_sha256(&envelope.standard_sha256)
        || !valid_sha256(&envelope.source_sha256)
        || !valid_sha256(&envelope.spec_sha256)
        || !valid_sha256(&envelope.result_sha256)
    {
        return (
            Verdict::Fail,
            vec!["Malformed resource evidence identity".into()],
        );
    }
    if !valid_sha256(result_sha256) || envelope.result_sha256 != result_sha256 {
        return (
            Verdict::Fail,
            vec!["Resource result hash does not match the sealed envelope".into()],
        );
    }
    if result.schema_version != spec.schema_version
        || envelope.schema_version != result.schema_version
    {
        return (
            Verdict::Fail,
            vec!["Resource result, envelope and spec schema versions disagree".into()],
        );
    }
    if envelope.spec_sha256 != frozen.spec_sha256 || result.spec_sha256 != frozen.spec_sha256 {
        return (
            Verdict::Fail,
            vec!["Resource result was produced from a different probe spec".into()],
        );
    }
    let Some(provenance) = result.provenance.as_ref() else {
        return (
            Verdict::NotRun,
            vec![
                "Resource result has no production-time provenance; a later seal cannot bind it to current source"
                    .into(),
            ],
        );
    };
    if !valid_sha256(&provenance.standard_sha256)
        || !valid_sha256(&provenance.source_sha256)
        || !valid_sha256(&provenance.spec_sha256)
        || !valid_sha256(&provenance.lock_sha256)
        || !valid_sha256(&provenance.program_sha256)
        || provenance.produced_unix_seconds == 0
    {
        return (
            Verdict::Fail,
            vec!["Resource result carries a malformed provenance block".into()],
        );
    }
    if provenance.spec_sha256 != frozen.spec_sha256 {
        return (
            Verdict::Fail,
            vec!["Resource provenance names a different probe spec".into()],
        );
    }
    if envelope.standard_sha256 != provenance.standard_sha256
        || envelope.source_sha256 != provenance.source_sha256
        || envelope.spec_sha256 != provenance.spec_sha256
    {
        return (
            Verdict::Fail,
            vec![
                "Resource envelope identities disagree with the result's production provenance"
                    .into(),
            ],
        );
    }
    if let Some(program) = &envelope.program_sha256
        && program != &provenance.program_sha256
    {
        return (
            Verdict::Fail,
            vec!["Resource envelope program hash disagrees with production provenance".into()],
        );
    }
    if let Some(lock) = &envelope.lock_sha256
        && lock != &provenance.lock_sha256
    {
        return (
            Verdict::Fail,
            vec!["Resource envelope lockfile hash disagrees with production provenance".into()],
        );
    }
    if let Some(produced) = envelope.produced_unix_seconds
        && produced != provenance.produced_unix_seconds
    {
        return (
            Verdict::Fail,
            vec!["Resource envelope creation time disagrees with production provenance".into()],
        );
    }
    if spec.schema_version == 2
        && (envelope.program_sha256.is_none()
            || envelope.lock_sha256.is_none()
            || envelope.produced_unix_seconds.is_none())
    {
        return (
            Verdict::Fail,
            vec![
                "Schema 2 resource evidence requires program, lock and creation-time identities"
                    .into(),
            ],
        );
    }
    if provenance.standard_sha256 != standard_sha256 || provenance.source_sha256 != source_sha256 {
        return (
            Verdict::NotRun,
            vec!["Resource result was produced for a different standard or source version".into()],
        );
    }
    if provenance.lock_sha256 != expected_lock_sha256 {
        return (
            Verdict::NotRun,
            vec!["Resource result was produced against a different dependency lockfile".into()],
        );
    }
    if result.schema_version != 1 && result.schema_version != 2 {
        return (
            Verdict::Fail,
            vec!["Resource result schema_version is unsupported".into()],
        );
    }
    if !result.identity.release {
        return (
            Verdict::Fail,
            vec!["Resource result is not a release-build probe".into()],
        );
    }
    if result.identity.adapter.trim().is_empty()
        || result.identity.backend.trim().is_empty()
        || !matches!(
            result.identity.device_type.as_str(),
            "IntegratedGpu" | "DiscreteGpu"
        )
        || result.identity.format != "Rgba8UnormSrgb"
        || result.identity.sample_count != 4
    {
        return (
            Verdict::Fail,
            vec!["Resource probe requires a hardware GPU, sRGB target and MSAA4 identity".into()],
        );
    }
    let ids: Vec<&str> = result
        .phases
        .iter()
        .map(|phase| phase.id.as_str())
        .collect();
    if ids != PHASES {
        return (
            Verdict::Fail,
            vec![format!(
                "Resource probe phases are {ids:?}, expected {PHASES:?}"
            )],
        );
    }
    if result.path_count != frozen.path_count
        || result.rounds != frozen.rounds
        || result.release.len() != object_count
        || result.churn.creations_per_round.len() != frozen.rounds as usize
        || result.churn.resident_after_clear.len() != frozen.rounds as usize
    {
        return (
            Verdict::Fail,
            vec!["Resource result inventory does not match the frozen probe identity".into()],
        );
    }

    let path_count = spec.paths.len() as u32;
    let line_count = spec.lines.len() as u32;
    let dash_count = spec.lines.iter().filter(|line| line.dash.is_some()).count() as u32;
    let mut details = Vec::new();
    let mut failed = Vec::new();
    fn check(failed: &mut Vec<String>, name: &str, ok: bool, message: String) {
        if !ok {
            failed.push(format!("{name}: {message}"));
        }
    }
    let cold = &result.phases[0];
    let steady = &result.phases[1];
    let update = &result.phases[2];
    let released = &result.phases[3];
    let empty = &result.phases[3];
    let rebuild = &result.phases[4];

    check(
        &mut failed,
        "cold_allocates",
        cold.buffer_creations > 0
            && cold.draw_calls > 0
            && cold.curve_count == path_count
            && cold.line_count == line_count
            && cold.dash_line_count == dash_count
            && (path_count == 0
                || (cold.curve_command_count as usize >= spec.paths.len()
                    && cold.curve_point_capacity > 0
                    && cold.curve_run_count > 0))
            && (line_count == 0 || cold.point_upload_bytes > 0)
            && (dash_count == 0 || (cold.dash_tessellations > 0 && cold.dash_upload_bytes > 0)),
        format!(
            "first draw created {} buffers in {} calls, drew {} lines/{} dashes/{} paths, uploaded {} point bytes and {} command bytes",
            cold.buffer_creations,
            cold.draw_calls,
            cold.line_count,
            cold.dash_line_count,
            cold.curve_count,
            cold.point_upload_bytes,
            cold.curve_command_upload_bytes
        ),
    );
    check(
        &mut failed,
        "steady_is_free",
        steady.buffer_creations == 0
            && steady.uploads() == 0
            && steady.curve_expansions == 0
            && steady.curve_scanned_commands == 0
            && steady.data_point_scans == 0
            && steady.dash_tessellations == 0
            && steady.dash_scan_points == 0
            && steady.draw_calls > 0,
        format!(
            "identical redraw created {} buffers, uploaded {} bytes, scanned {} points and {} commands, expanded {} times, tessellated dashes {} times",
            steady.buffer_creations,
            steady.uploads(),
            steady.data_point_scans,
            steady.curve_scanned_commands,
            steady.curve_expansions,
            steady.dash_tessellations
        ),
    );
    check(
        &mut failed,
        "update_reencodes_once",
        update.buffer_creations == 0
            && update.curve_expansions == path_count
            && (path_count == 0 || update.curve_command_upload_bytes > 0)
            && (line_count == 0 || (update.point_upload_bytes > 0 && update.data_point_scans > 0))
            && update.dash_tessellations == dash_count
            && (dash_count == 0 || update.dash_upload_bytes > 0),
        format!(
            "data update created {} buffers, uploaded {} point/{} command bytes, scanned {} points, expanded {} of {} paths and tessellated {} of {} dash lines",
            update.buffer_creations,
            update.point_upload_bytes,
            update.curve_command_upload_bytes,
            update.data_point_scans,
            update.curve_expansions,
            path_count,
            update.dash_tessellations,
            dash_count
        ),
    );
    check(
        &mut failed,
        "release_returns_to_zero",
        result.release.iter().all(Option::is_none)
            && released.resident_paths == 0
            && released.resident_lines == 0
            && empty.resident_paths == 0
            && empty.resident_lines == 0
            && empty.draw_calls == 0
            && empty.curve_count == 0
            && empty.line_count == 0,
        format!(
            "after clear, {} of {} objects still report resident state; the empty frame drew {} lines/{} paths",
            result
                .release
                .iter()
                .filter(|status| status.is_some())
                .count(),
            result.release.len(),
            empty.line_count,
            empty.curve_count
        ),
    );
    check(
        &mut failed,
        "rebuild_reallocates",
        rebuild.buffer_creations > 0
            && rebuild.draw_calls > 0
            && (path_count == 0 || rebuild.curve_command_upload_bytes > 0)
            && (line_count == 0 || rebuild.point_upload_bytes > 0),
        format!(
            "redraw after release created {} buffers and uploaded {} point/{} command bytes",
            rebuild.buffer_creations,
            rebuild.point_upload_bytes,
            rebuild.curve_command_upload_bytes
        ),
    );
    let first = result
        .churn
        .creations_per_round
        .first()
        .copied()
        .unwrap_or(0);
    check(
        &mut failed,
        "churn_is_flat",
        first > 0
            && result
                .churn
                .creations_per_round
                .iter()
                .all(|count| *count == first),
        format!(
            "churn creations per round are {:?}",
            result.churn.creations_per_round
        ),
    );
    check(
        &mut failed,
        "churn_releases_every_round",
        result
            .churn
            .resident_after_clear
            .iter()
            .all(|count| *count == 0),
        format!(
            "resident paths after clear per round are {:?}",
            result.churn.resident_after_clear
        ),
    );
    let measured_growth = result
        .churn
        .working_set_after_bytes
        .saturating_sub(result.churn.working_set_before_bytes);
    if measured_growth != result.churn.working_set_growth_bytes {
        failed.push(format!(
            "churn_growth: recorded {} bytes but the sampled working set implies {measured_growth}",
            result.churn.working_set_growth_bytes
        ));
    }
    details.push(format!(
        "probe: {} paths + {} lines ({} dashed), {} rounds, adapter {} / {} / {} driver {} (format {}, {}x MSAA)",
        path_count,
        line_count,
        dash_count,
        result.rounds,
        result.identity.adapter,
        result.identity.backend,
        result.identity.device_type,
        result.identity.driver,
        result.identity.format,
        result.identity.sample_count
    ));
    details.push(format!(
        "steady redraw: 0 buffers, 0 uploads; update: 0 buffers, {} path expansions and {} dash tessellations; release: 0 resident objects",
        path_count, dash_count
    ));
    details.push(format!(
        "measured peak RSS {} bytes, churn working-set growth {} bytes",
        result.churn.peak_rss_bytes, measured_growth
    ));
    if spec.schema_version == 2 {
        check_scenarios(&mut failed, &mut details, result, spec);
    }
    if let Some(limit) = budget.max_peak_rss_bytes {
        check(
            &mut failed,
            "peak_rss_budget",
            result.churn.peak_rss_bytes <= limit,
            format!(
                "{} bytes exceeds the frozen limit {limit}",
                result.churn.peak_rss_bytes
            ),
        );
    }
    if let Some(limit) = budget.max_churn_growth_bytes {
        check(
            &mut failed,
            "churn_growth_budget",
            measured_growth <= limit,
            format!("{measured_growth} bytes exceeds the frozen limit {limit}"),
        );
    }
    if !failed.is_empty() {
        details.extend(failed);
        return (Verdict::Fail, details);
    }
    if spec.schema_version == 1 {
        details.push(
            "Schema 1 covers closed paths only; expanded Line2D, dash, capacity, multi-renderer and create/close coverage is required before resource PASS"
                .into(),
        );
        return (Verdict::ReviewRequired, details);
    }
    if budget.ready() {
        details.push("Frozen resource budgets met".into());
        details.push("Expanded resource scenario coverage complete".into());
        (Verdict::Pass, details)
    } else {
        details.push("Resource budgets are pending approval; measured values above are the calibration basis".into());
        (Verdict::ReviewRequired, details)
    }
}
