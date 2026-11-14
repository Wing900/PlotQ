//! Round-3 transparent-route policy contract (C, independent verification).
//!
//! `product-abi.md` section 3 fixes the observable policy surface: the default
//! strategy, the route names written into reports, and the rejection reasons a
//! caller can act on. These cases pin that surface so a later refactor cannot
//! quietly change what a measurement run means.
//!
//! Requires the product feature `experimental-depth`; A registers this file as
//! a test target with `required-features = ["experimental-depth"]`.
//!
//! What this file does not prove: that the capability matrix rejects the right
//! frames, that `Auto` falls back before touching resources, or that a frame
//! renders correctly. Those need a device and belong to the GPU run.

use matplotlib_gx_core::render::{
    DepthFrameReport, DepthUnsupported, TransparentRoute, TransparentStrategy,
};

#[test]
fn the_default_strategy_keeps_the_historical_path() {
    assert_eq!(
        TransparentStrategy::default(),
        TransparentStrategy::Composite,
        "an unconfigured renderer must stay on the historical composite path"
    );
}

#[test]
fn route_names_are_stable_report_strings() {
    assert_eq!(TransparentRoute::Composite.to_string(), "composite");
    assert_eq!(TransparentRoute::OrderedMsaa.to_string(), "ordered-msaa");
}

#[test]
fn route_names_are_distinct() {
    assert_ne!(TransparentRoute::Composite, TransparentRoute::OrderedMsaa);
    assert_ne!(
        TransparentRoute::Composite.to_string(),
        TransparentRoute::OrderedMsaa.to_string()
    );
}

#[test]
fn every_rejection_reason_names_the_offending_input() {
    let cases = [
        (
            DepthUnsupported::SampleCount { actual: 1 },
            "sample_count=4",
        ),
        (DepthUnsupported::TransparentBackground, "opaque background"),
        (DepthUnsupported::Dash { slot: 7 }, "slot 7"),
        (
            DepthUnsupported::ArtistLimit {
                artists: 70_000,
                limit: 65_536,
            },
            "70000",
        ),
        (DepthUnsupported::LayerOverride { slot: 3 }, "slot 3"),
    ];
    for (reason, expected) in cases {
        let text = reason.to_string();
        assert!(
            text.contains(expected),
            "`{text}` does not name `{expected}`; a caller cannot act on it"
        );
    }
}

#[test]
fn rejection_reasons_carry_their_measured_value() {
    let actual = 2;
    let text = DepthUnsupported::SampleCount { actual }.to_string();
    assert!(
        text.contains(&actual.to_string()),
        "the rejection must report the actual sample count, got `{text}`"
    );

    let artists = 70_000;
    let limit = 65_536;
    let text = DepthUnsupported::ArtistLimit { artists, limit }.to_string();
    assert!(text.contains(&artists.to_string()), "missing artist count");
    assert!(text.contains(&limit.to_string()), "missing artist limit");
}

#[test]
fn rejections_are_comparable_and_copyable() {
    let reason = DepthUnsupported::Dash { slot: 2 };
    let copy = reason;
    assert_eq!(reason, copy, "rejection reasons must compare by value");
    assert_ne!(reason, DepthUnsupported::Dash { slot: 3 });
}

#[test]
fn rejections_are_errors() {
    fn assert_error<E: std::error::Error>(_: &E) {}
    assert_error(&DepthUnsupported::TransparentBackground);
}

#[test]
fn a_default_depth_report_claims_no_work() {
    let report = DepthFrameReport::default();
    assert_eq!(report.color_passes, 0);
    assert_eq!(report.resolves, 0);
    assert_eq!(report.submits, 0);
    assert_eq!(report.line_draws, 0);
    assert_eq!(report.curve_draws, 0);
    assert_eq!(report.slots_total, 0);
    assert_eq!(report.slots_drawn, 0);
    assert_eq!(report.planned_draws, 0);
    assert_eq!(report.upload_bytes, 0);
    assert_eq!(report.buffer_creations, 0);
    assert_eq!(report.compute_calls, 0);
    assert_eq!(report.target_bytes, 0);
    assert_eq!(report.rank_cap, 0);
    assert_eq!(report.present_passes, 0);
}

#[test]
fn a_depth_report_exposes_the_counters_a_run_must_record() {
    // Every field the checklist requires the run to report must be readable
    // through the public type. This is a compile-time assertion with a runtime
    // body so a removed field fails here rather than in the report.
    let report = DepthFrameReport {
        color_passes: 1,
        resolves: 1,
        submits: 1,
        line_draws: 2,
        curve_draws: 0,
        slots_total: 2,
        slots_drawn: 2,
        z_min: 0.5,
        z_max: 0.9,
        planned_draws: 2,
        upload_bytes: 80,
        buffer_creations: 1,
        compute_calls: 0,
        target_bytes: 1,
        rank_cap: 65_536,
        present_passes: 0,
        instanced_draws: 0,
        instanced_instances: 0,
        instanced_upload_bytes: 0,
        legacy_line_draws: 0,
        consumed_uniforms: Vec::new(),
    };
    assert_eq!(report.rank_cap, 65_536);
    assert_eq!(report.color_passes + report.resolves, 2);
    assert!(report.z_min <= report.z_max);
    assert_eq!(report.instanced_draws, 0);
}
