//! Re-derive lifecycle invariants from already collected records.
use super::{
    Envelope, FrozenProbe, PHASES, ProbeResult, ProbeSpec, ResourceBudget, Verdict, valid_sha256,
    validate_spec,
};

/// Derive the verdict from already-loaded evidence.
///
/// `envelope` is `None` when the harness never wrote one, which means the probe
/// was not executed for this source and standard. `spec_sha256` is the hash of
/// the spec bytes the caller actually read; it must match both the frozen probe
/// identity and the result's own claim.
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
    if spec.paths.len() != frozen.path_count as usize || spec.rounds != frozen.rounds {
        return (
            Verdict::Fail,
            vec![format!(
                "probe spec declares {} paths and {} rounds, frozen identity requires {} and {}",
                spec.paths.len(),
                spec.rounds,
                frozen.path_count,
                frozen.rounds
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
    if envelope.schema_version != 1
        || !valid_sha256(&envelope.standard_sha256)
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
    if envelope.standard_sha256 != standard_sha256 || envelope.source_sha256 != source_sha256 {
        return (
            Verdict::NotRun,
            vec!["Resource evidence belongs to a different standard or source version".into()],
        );
    }
    if envelope.spec_sha256 != frozen.spec_sha256 || result.spec_sha256 != frozen.spec_sha256 {
        return (
            Verdict::Fail,
            vec!["Resource result was produced from a different probe spec".into()],
        );
    }
    if result.schema_version != 1 || !result.identity.release {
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
        || result.release.len() != frozen.path_count as usize
        || result.churn.creations_per_round.len() != frozen.rounds as usize
        || result.churn.resident_after_clear.len() != frozen.rounds as usize
    {
        return (
            Verdict::Fail,
            vec!["Resource result inventory does not match the frozen probe identity".into()],
        );
    }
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
    let rebuild = &result.phases[4];

    check(
        &mut failed,
        "cold_allocates",
        cold.buffer_creations > 0
            && cold.curve_command_upload_bytes > 0
            && cold.curve_count as usize == spec.paths.len()
            && cold.curve_command_count as usize >= spec.paths.len()
            && cold.curve_point_capacity > 0
            && cold.curve_run_count > 0
            && cold.draw_calls > 0,
        format!(
            "first draw created {} buffers in {} calls, uploaded {} command bytes and reserved {} points for {} paths",
            cold.buffer_creations,
            cold.draw_calls,
            cold.curve_command_upload_bytes,
            cold.curve_point_capacity,
            cold.curve_count
        ),
    );
    check(
        &mut failed,
        "steady_is_free",
        steady.buffer_creations == 0
            && steady.uploads() == 0
            && steady.curve_expansions == 0
            && steady.curve_scanned_commands == 0,
        format!(
            "identical redraw created {} buffers, uploaded {} bytes, expanded {} times and scanned {} commands",
            steady.buffer_creations,
            steady.uploads(),
            steady.curve_expansions,
            steady.curve_scanned_commands
        ),
    );
    check(
        &mut failed,
        "update_reencodes_once",
        update.buffer_creations == 0
            && update.curve_command_upload_bytes > 0
            && update.curve_expansions == frozen.path_count,
        format!(
            "data update created {} buffers, uploaded {} command bytes and expanded {} times",
            update.buffer_creations, update.curve_command_upload_bytes, update.curve_expansions
        ),
    );
    check(
        &mut failed,
        "release_returns_to_zero",
        result.release.iter().all(Option::is_none) && released.resident_paths == 0,
        format!(
            "after clear, {} of {} paths still report resident state and the empty frame reports {}",
            result
                .release
                .iter()
                .filter(|status| status.is_some())
                .count(),
            result.release.len(),
            released.resident_paths
        ),
    );
    check(
        &mut failed,
        "rebuild_reallocates",
        rebuild.buffer_creations > 0 && rebuild.curve_command_upload_bytes > 0,
        format!(
            "redraw after release created {} buffers and uploaded {} command bytes",
            rebuild.buffer_creations, rebuild.curve_command_upload_bytes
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
        "probe: {} paths, {} rounds, adapter {} / {} / {} driver {} (format {}, {}x MSAA)",
        result.path_count,
        result.rounds,
        result.identity.adapter,
        result.identity.backend,
        result.identity.device_type,
        result.identity.driver,
        result.identity.format,
        result.identity.sample_count
    ));
    details.push(
        format!("steady redraw: 0 buffers, 0 upload bytes; update: 0 buffers, {} path expansions; release: 0 resident paths", frozen.path_count),
    );
    details.push(format!(
        "measured peak RSS {} bytes, churn working-set growth {} bytes",
        result.churn.peak_rss_bytes, measured_growth
    ));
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
    if budget.ready() {
        details.push("Frozen resource budgets met".into());
        (Verdict::Pass, details)
    } else {
        details.push("Resource budgets are pending approval; measured values above are the calibration basis".into());
        (Verdict::ReviewRequired, details)
    }
}
