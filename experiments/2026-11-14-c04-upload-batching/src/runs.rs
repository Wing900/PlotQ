//! Run modes: trace-driven, host-only and device-driven.

use std::time::Instant;

use crate::cli::{Arms, Config};
use crate::input::{SceneSpec, frame_writes, leases_for};
use crate::metrics::{ArmSummary, FrameSample};
use crate::report::{MergeReport, RunReport, SceneReport};
use crate::span::{BlockReason, analyse_u1, plan_u0, plan_u2};
use crate::{correctness, input, resources, span, trace, upload};

pub const PRODUCT_HEAD: &str = "e9d2784f78d92d60a2406503692b4b8808f653bb";
pub const UPLOAD_MOD_SHA256: &str = "b68b9d6f03dadccc";

/// Plan one recorded frame with every arm.
///
/// The trace is authoritative: target offsets, lengths and issue order come from
/// the product, so this run contains no lease-model assumption. Both formats are
/// accepted: the experiment's own, and the product's `upload-trace-*.json`
/// recording, which is converted first.
///
/// Byte comparison is skipped when the trace carries digest-only payloads or
/// prior-frame ownership, because those cannot be reproduced on the host. A
/// converted product trace always declares its lease tails as prior-frame
/// ownership, so its byte comparison stays off and only the copy and byte
/// counts are reported.
pub fn run_trace(config: &Config, path: &str) -> Result<(), String> {
    let json =
        std::fs::read_to_string(path).map_err(|error| format!("trace read failed: {error}"))?;
    let trace = trace::TraceFile::parse_any(&json)?;
    let mut scene_reports = Vec::new();
    let mut merge_reports = Vec::new();
    let mut correctness_reports = Vec::new();
    let mut notes = vec![
        "trace run: offsets and lengths come from the product".to_string(),
        "u1 is analysis only and issues no copies".to_string(),
    ];
    if trace.adapter.starts_with("product-trace") {
        notes.push(
            "product trace: leases rebuilt from recorded point/run-id geometry, tails declared prior_frame"
                .to_string(),
        );
        notes.push(
            "product trace: uniform slot interiors stay unowned, so uniform writes are not merged"
                .to_string(),
        );
        notes.push(
            "product trace: prior-frame lease tails have no host bytes, so u2 leaves them uncovered"
                .to_string(),
        );
    }

    for frame in &trace.frames {
        let prepared = frame.prepare()?;
        let name = format!("trace-f{}", prepared.frame_id);
        let u0 = plan_u0(&prepared.writes);
        let owned: Vec<span::OwnedRange> = prepared
            .owned
            .iter()
            .filter(|(_, _, bytes)| !bytes.is_empty())
            .map(|(target, offset, bytes)| span::OwnedRange::known(*target, *offset, bytes.clone()))
            .collect();
        let u2 = plan_u2(&prepared.writes, &owned);
        let analysis = analyse_u1(&u0);

        if prepared.comparable && matches!(config.arms, Arms::Compare | Arms::All) {
            let initial = span::prior_frame(prepared.capacities);
            let checks = correctness::compare_plans(&name, &u0, &u2, &initial);
            if checks.iter().any(|check| !check.u0_vs_u2_equal) {
                return Err(format!("byte comparison failed for {name}"));
            }
            correctness_reports.extend(checks);
        } else if !prepared.comparable {
            notes.push(format!(
                "{name}: byte comparison skipped, trace carries digest-only payload or prior-frame ownership"
            ));
        }

        merge_reports.push(MergeReport {
            scene: name.clone(),
            candidates: analysis.candidates.len(),
            merged_spans: analysis.merged_spans,
            max_merge: analysis.max_merge(),
            blocked_target: analysis.reason_count(BlockReason::Target),
            blocked_dest_gap: analysis.reason_count(BlockReason::DestGap),
            blocked_source_gap: analysis.reason_count(BlockReason::SourceGap),
            blocked_overlap: analysis.reason_count(BlockReason::Overlap),
        });

        for (arm, plan) in [("u0-trace", &u0), ("u2-trace", &u2)] {
            let counters = upload::Counters {
                copies: plan.copy_count(),
                staged_bytes: plan.arena_bytes(),
                requested_bytes: plan.requested_bytes,
                effective_bytes: plan.effective_bytes,
                fill_bytes: plan.fill_bytes,
                empty_writes: plan.empty_writes,
                fallback: false,
                slot_bytes: 0,
            };
            let sample = FrameSample::new(prepared.frame_id, upload::Timings::default(), counters);
            scene_reports.push(SceneReport {
                scene: name.clone(),
                lines: 0,
                mode: "trace".to_string(),
                layout: "trace".to_string(),
                summary: ArmSummary::build(arm, &[sample]),
            });
        }
    }

    let report = RunReport {
        product_head: trace.product_head.clone(),
        upload_mod_sha256_prefix: trace.upload_mod_sha256.chars().take(16).collect(),
        adapter: format!("trace ({})", trace.adapter),
        warmup_frames: 0,
        timed_frames: trace.frames.len() as u64,
        setup_us: 0.0,
        scenes: scene_reports,
        merges: merge_reports,
        correctness: correctness_reports,
        notes,
    };
    println!("{}", report.to_json());
    Ok(())
}

/// Write a synthetic trace for the selected scenes.
///
/// This proves the trace loader end to end before A's recording exists, and it
/// gives A a concrete example of the format to fill in.
pub fn emit_trace(config: &Config, path: &str) -> Result<(), String> {
    let mut frames = Vec::new();
    for scene in &config.scenes {
        let trace = trace::synthetic_trace(scene, 0);
        frames.extend(trace.frames);
    }
    let file = trace::TraceFile {
        product_head: PRODUCT_HEAD.to_string(),
        upload_mod_sha256: UPLOAD_MOD_SHA256.to_string(),
        adapter: "synthetic".to_string(),
        frames,
    };
    let json = serde_json::to_string_pretty(&file)
        .map_err(|error| format!("trace serialization failed: {error}"))?;
    std::fs::write(path, json).map_err(|error| format!("trace write failed: {error}"))?;
    eprintln!("wrote {} frames to {path}", file.frames.len());
    Ok(())
}

/// Device run: open one adapter, then plan and execute every scene.
pub fn run_device(config: &Config) -> Result<(), String> {
    let setup_start = Instant::now();
    let widest = config
        .scenes
        .iter()
        .max_by_key(|scene| scene.lines)
        .copied()
        .unwrap_or(input::SceneSpec {
            lines: 1,
            mode: input::UpdateMode::Dense,
            layout: input::Layout::Sequential,
            leases: input::LeaseLayout::Contiguous,
        });
    let resources = resources::Resources::new(&widest)?;
    let setup_us = setup_start.elapsed().as_secs_f64() * 1e6;

    let mut scene_reports = Vec::new();
    let mut merge_reports = Vec::new();
    let mut correctness_reports = Vec::new();

    for scene in &config.scenes {
        let (summaries, merge) = run_scene(config, scene, Some(&resources))?;
        for summary in summaries {
            scene_reports.push(SceneReport {
                scene: scene.name(),
                lines: scene.lines,
                mode: scene.mode.label().to_string(),
                layout: scene.layout.label().to_string(),
                summary,
            });
        }
        merge_reports.push(merge);
        let writes = frame_writes(scene, 0);
        let initial = span::prior_frame(sizes(scene));
        let owned = padding_ranges(scene, &initial);
        let checks = correctness::compare_on_device(
            &scene.name(),
            &resources,
            &plan_u0(&writes),
            &plan_u2(&writes, &owned),
        )?;
        if checks.iter().any(|check| !check.u0_vs_u2_equal) {
            return Err(format!("byte comparison failed for {}", scene.name()));
        }
        correctness_reports.extend(checks);
    }

    let report = RunReport {
        product_head: PRODUCT_HEAD.to_string(),
        upload_mod_sha256_prefix: UPLOAD_MOD_SHA256.to_string(),
        adapter: resources.adapter.clone(),
        warmup_frames: config.warmup,
        timed_frames: config.frames,
        setup_us,
        scenes: scene_reports,
        merges: merge_reports,
        correctness: correctness_reports,
        notes: vec![
            "wait_us is a host-side block, not GPU execution time".to_string(),
            "plan_us is planner CPU cost, measured outside encode".to_string(),
            "u1 is analysis only and issues no copies".to_string(),
        ],
    };
    println!("{}", report.to_json());
    Ok(())
}

/// Plan and execute one scene, warmup frames included.
fn run_scene(
    config: &Config,
    scene: &SceneSpec,
    resources: Option<&resources::Resources>,
) -> Result<(Vec<ArmSummary>, MergeReport), String> {
    let mut summaries = Vec::new();
    let mut merge = MergeReport {
        scene: scene.name(),
        candidates: 0,
        merged_spans: 0,
        max_merge: 0,
        blocked_target: 0,
        blocked_dest_gap: 0,
        blocked_source_gap: 0,
        blocked_overlap: 0,
    };

    let initial = span::prior_frame(sizes(scene));
    let owned = padding_ranges(scene, &initial);
    let mut u0_samples: Vec<FrameSample> = Vec::new();
    let mut u2_samples: Vec<FrameSample> = Vec::new();

    for frame in 0..config.warmup + config.frames {
        let timed = frame >= config.warmup;
        let writes = frame_writes(scene, frame);

        let plan_start = Instant::now();
        let u0 = plan_u0(&writes);
        let u0_plan_time = plan_start.elapsed();

        let plan_start = Instant::now();
        let u2 = plan_u2(&writes, &owned);
        let u2_plan_time = plan_start.elapsed();

        if timed && matches!(config.arms, Arms::All | Arms::Compare) {
            let analysis = analyse_u1(&u0);
            merge.candidates = analysis.candidates.len();
            merge.merged_spans = analysis.merged_spans;
            merge.max_merge = analysis.max_merge();
            merge.blocked_target = analysis.reason_count(BlockReason::Target);
            merge.blocked_dest_gap = analysis.reason_count(BlockReason::DestGap);
            merge.blocked_source_gap = analysis.reason_count(BlockReason::SourceGap);
            merge.blocked_overlap = analysis.reason_count(BlockReason::Overlap);
        }

        if timed {
            let host_checks = correctness::compare_plans(&scene.name(), &u0, &u2, &initial);
            if host_checks.iter().any(|check| !check.u0_vs_u2_equal) {
                return Err(format!("host byte comparison failed for {}", scene.name()));
            }
        }

        if let Some(resources) = resources {
            let (u0_timings, u0_counters) = upload::execute_timed(resources, &u0, u0_plan_time)?;
            if timed {
                u0_samples.push(FrameSample::new(frame, u0_timings, u0_counters));
            }
            if matches!(config.arms, Arms::Compare | Arms::All) {
                let (u2_timings, u2_counters) =
                    upload::execute_timed(resources, &u2, u2_plan_time)?;
                if timed {
                    u2_samples.push(FrameSample::new(frame, u2_timings, u2_counters));
                }
            }
        } else if timed {
            u0_samples.push(FrameSample::new(
                frame,
                upload::Timings {
                    plan: u0_plan_time,
                    ..Default::default()
                },
                counters_of(&u0),
            ));
            u2_samples.push(FrameSample::new(
                frame,
                upload::Timings {
                    plan: u2_plan_time,
                    ..Default::default()
                },
                counters_of(&u2),
            ));
        }
    }

    if !u0_samples.is_empty() {
        summaries.push(ArmSummary::build(
            if resources.is_some() { "u0" } else { "u0-plan" },
            &u0_samples,
        ));
    }
    if !u2_samples.is_empty() && matches!(config.arms, Arms::Compare | Arms::All) {
        summaries.push(ArmSummary::build(
            if resources.is_some() { "u2" } else { "u2-plan" },
            &u2_samples,
        ));
    }

    Ok((summaries, merge))
}

/// Counters for a plan that was never executed.
fn counters_of(plan: &span::Plan) -> upload::Counters {
    upload::Counters {
        copies: plan.copy_count(),
        staged_bytes: plan.arena_bytes(),
        requested_bytes: plan.requested_bytes,
        effective_bytes: plan.effective_bytes,
        fill_bytes: plan.fill_bytes,
        empty_writes: plan.empty_writes,
        fallback: false,
        slot_bytes: 0,
    }
}

/// Host-only run: plan every scene, report copy and byte counts, compare the
/// two plans byte for byte. No device is opened, so no GPU sample is produced.
pub fn run_host_only(config: &Config) -> Result<(), String> {
    let mut scene_reports = Vec::new();
    let mut merge_reports = Vec::new();
    let mut correctness_reports = Vec::new();
    for scene in &config.scenes {
        let writes = frame_writes(scene, 0);
        let initial = span::prior_frame(sizes(scene));
        let owned = padding_ranges(scene, &initial);
        let u0 = plan_u0(&writes);
        let u2 = plan_u2(&writes, &owned);
        let analysis = analyse_u1(&u0);
        correctness_reports.extend(correctness::compare_plans(
            &scene.name(),
            &u0,
            &u2,
            &initial,
        ));
        merge_reports.push(MergeReport {
            scene: scene.name(),
            candidates: analysis.candidates.len(),
            merged_spans: analysis.merged_spans,
            max_merge: analysis.max_merge(),
            blocked_target: analysis.reason_count(BlockReason::Target),
            blocked_dest_gap: analysis.reason_count(BlockReason::DestGap),
            blocked_source_gap: analysis.reason_count(BlockReason::SourceGap),
            blocked_overlap: analysis.reason_count(BlockReason::Overlap),
        });
        for (arm, plan) in [("u0-plan", &u0), ("u2-plan", &u2)] {
            let sample = FrameSample::new(0, upload::Timings::default(), counters_of(plan));
            scene_reports.push(SceneReport {
                scene: scene.name(),
                lines: scene.lines,
                mode: scene.mode.label().to_string(),
                layout: scene.layout.label().to_string(),
                summary: ArmSummary::build(arm, &[sample]),
            });
        }
    }
    let report = RunReport {
        product_head: PRODUCT_HEAD.to_string(),
        upload_mod_sha256_prefix: UPLOAD_MOD_SHA256.to_string(),
        adapter: "host-only (no device opened)".to_string(),
        warmup_frames: 0,
        timed_frames: 1,
        setup_us: 0.0,
        scenes: scene_reports,
        merges: merge_reports,
        correctness: correctness_reports,
        notes: vec![
            "host-only run: no device, no submit, no wait".to_string(),
            "fill_bytes is coverage no write asked for".to_string(),
            "u1 is analysis only and issues no copies".to_string(),
        ],
    };
    println!("{}", report.to_json());
    Ok(())
}

/// Target buffer sizes for one scene.
fn sizes(scene: &SceneSpec) -> [u64; 4] {
    let high = leases_for(scene)
        .iter()
        .map(|lease| lease.point_offset + lease.point_capacity)
        .max()
        .unwrap_or(0)
        .max(input::MIN_POINT_CAPACITY);
    [
        high * input::POINT_STRIDE_BYTES,
        high * input::RUN_ID_STRIDE_BYTES,
        scene.lines as u64 * input::UNIFORM_SLOT_BYTES,
        scene.lines as u64 * input::INSTANCE_STRIDE_BYTES,
    ]
}

/// Alignment padding this frame owns: the unused tail of every lease, with the
/// bytes the buffer already holds there.
///
/// Only the lease's own reserved range is declared. Uniform slot interiors and
/// other live artists are not padding and stay unowned.
fn padding_ranges(scene: &SceneSpec, initial: &[Vec<u8>; 4]) -> Vec<span::OwnedRange> {
    let mut owned = Vec::new();
    for lease in leases_for(scene) {
        let payload_end = lease.point_offset + input::POINTS_PER_LINE;
        let lease_end = lease.point_offset + lease.point_capacity;
        if lease_end <= payload_end {
            continue;
        }
        let points_start = (payload_end * input::POINT_STRIDE_BYTES) as usize;
        let points_end = (lease_end * input::POINT_STRIDE_BYTES) as usize;
        owned.push(span::OwnedRange::known(
            input::Target::Points,
            points_start as u64,
            initial[0][points_start..points_end].to_vec(),
        ));
        let run_start = (payload_end * input::RUN_ID_STRIDE_BYTES) as usize;
        let run_end = (lease_end * input::RUN_ID_STRIDE_BYTES) as usize;
        owned.push(span::OwnedRange::known(
            input::Target::RunIds,
            run_start as u64,
            initial[1][run_start..run_end].to_vec(),
        ));
    }
    owned
}
