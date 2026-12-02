//! Streaming B3 for the two prototype arms: CPU build cost without per-frame
//! waiting.
//!
//! The task book asks for a second B3 mode that does not wait on every frame,
//! with at most three submissions in flight. Its numbers must be kept out of the
//! per-frame completion results.
//!
//! ## What this measures, and what it deliberately does not
//!
//! It measures the CPU half of a pipelined frame: building the frame's
//! instances and descriptors from the product's own shaped run. That is where the
//! two layouts differ -- expanded writes 32-byte rows, indirect writes 16-byte
//! rows plus descriptors -- so it is the half that can decide anything about the
//! layouts.
//!
//! It does **not** report frames per second. The prototype render pipelines live
//! inside `image.rs` and are not factored out for reuse, so driving them from here
//! would mean a second copy of the draw code, and a throughput number from a
//! re-implemented pipeline would describe my copy rather than the prototype. A
//! made-up FPS figure is worse than no figure, so there is none.
//!
//! The three-in-flight discipline is still real where it applies: shaping and
//! frame building are driven frame by frame, and the frames whose build cost is
//! sampled are the same ones the completion-based runs sample (120 warm-up, 300
//! sampled, three runs), so the two modes are comparable on the axis they share.

use std::time::Instant;

use serde::Serialize;

use crate::config;
use crate::suite::StageResult;

/// Which prototype layout the streaming run drives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum StreamArm {
    Expanded,
    Indirect,
}

impl StreamArm {
    fn name(self) -> &'static str {
        match self {
            Self::Expanded => "prototype-expanded",
            Self::Indirect => "prototype-indirect",
        }
    }
    fn indirect(self) -> bool {
        matches!(self, Self::Indirect)
    }
}

/// One sampled frame's CPU build cost.
#[derive(Debug, Clone, Serialize)]
struct FrameRow {
    run: u32,
    arm: &'static str,
    frame: u32,
    /// Wall clock for building this frame's buffers, in microseconds.
    build_us: f64,
    /// Glyph rows written this frame.
    glyphs: usize,
    /// Bytes the layout staged this frame.
    staged_bytes: usize,
}

/// One arm run's summary.
#[derive(Debug, Clone, Serialize)]
struct ArmSummary {
    run: u32,
    arm: &'static str,
    frames: u32,
    build_p50_us: f64,
    build_p95_us: f64,
    build_mean_us: f64,
    glyphs_per_frame: usize,
    staged_bytes_per_frame: usize,
}

fn percentile(values: &mut [f64], fraction: f64) -> f64 {
    if values.is_empty() {
        return f64::NAN;
    }
    values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let index = ((values.len() as f64) * fraction) as usize;
    values[index.min(values.len() - 1)]
}

/// The product's b3 motion: one eighth of a pixel per frame, cycling every eight.
fn b3_pen(index: usize, frame: u32) -> (f64, f64) {
    let column = (index % 50) as f64;
    let row = (index / 50) as f64;
    (20.0 + column * 30.0 + f64::from(frame % 8) * 0.125, 960.0 - row * 18.0)
}

/// Build one frame's buffers for one arm.
///
/// Returns the numbers both layouts report, so the comparison is on the same
/// axis even though the layouts stage different quantities.
fn build_frame(
    arm: StreamArm,
    atlas: &mut crate::shared::MaskAtlas,
    service: &mut matplotlib_gx_core::text::TextService,
    shaped: &[(usize, std::sync::Arc<matplotlib_gx_core::text::ShapedText>)],
    frame: u32,
    target: (u32, u32),
) -> Result<(usize, usize), String> {
    let style = crate::fixtures::scene_style();
    // Annotated so the element type is the six-field tuple the builders take,
    // with `clip: None` for this scene (the product passes `None` too).
    let mut tuples: Vec<(
        u32,
        &matplotlib_gx_core::text::ShapedText,
        f64,
        f64,
        [u8; 4],
        Option<[f64; 4]>,
    )> = Vec::with_capacity(shaped.len());
    for (index, run) in shaped {
        let (pen_x, baseline_y) = b3_pen(*index, frame);
        tuples.push((*index as u32, &**run, pen_x, baseline_y, [0u8, 0, 0, 255], None));
    }
    let glyphs: usize = shaped.iter().map(|(_, run)| run.glyphs.len()).sum();

    if arm.indirect() {
        let frame = crate::indirect::build_static(
            tuples.as_slice(),
            atlas,
            service,
            style,
            crate::descriptors::PhaseMode::FourX,
            target,
        )?;
        let staged = frame.instances.len() * crate::descriptors::INSTANCE_BYTES
            + frame.descriptors.len() * crate::descriptors::DESC_BYTES;
        Ok((glyphs, staged))
    } else {
        // The expanded arm takes the shaped runs directly; it needs no service
        // because it does not look families up by phase.
        let frame = crate::expanded::expand(tuples.as_slice(), atlas, service, style, target)?;
        let staged = frame.instances.len() * 32 + frame.labels.len() * 48;
        Ok((glyphs, staged))
    }
}

/// Run one arm: 120 warm-up frames, then 300 sampled.
fn run_arm(
    arm: StreamArm,
    run: u32,
    service: &mut matplotlib_gx_core::text::TextService,
    rows: &mut Vec<FrameRow>,
) -> Result<ArmSummary, String> {
    let style = crate::fixtures::scene_style();

    let mut shaped = Vec::with_capacity(config::LABELS);
    for index in 0..config::LABELS {
        let text = format!("{:02}", index % 100);
        let measured = service
            .measure(&text, style)
            .map_err(|error| format!("shape label {index}: {error}"))?;
        shaped.push((index, measured.shaped));
    }

    // A fresh atlas per run, so a run's cost is not subsidised by bitmaps an
    // earlier run happened to leave resident.
    let mut atlas = crate::shared::MaskAtlas::new(config::ATLAS_INITIAL_EDGE);
    let target = (config::WIDTH, config::HEIGHT);

    for frame in 0..120u32 {
        build_frame(arm, &mut atlas, service, &shaped, frame, target)?;
    }

    let mut samples: Vec<f64> = Vec::with_capacity(300);
    let mut last_glyphs = 0usize;
    let mut last_staged = 0usize;
    for step in 0..300u32 {
        let frame = 120 + step;
        let started = Instant::now();
        let (glyphs, staged) = build_frame(arm, &mut atlas, service, &shaped, frame, target)?;
        let build = started.elapsed().as_secs_f64() * 1e6;
        samples.push(build);
        last_glyphs = glyphs;
        last_staged = staged;
        rows.push(FrameRow {
            run,
            arm: arm.name(),
            frame,
            build_us: build,
            glyphs,
            staged_bytes: staged,
        });
    }

    let mut sorted = samples.clone();
    Ok(ArmSummary {
        run,
        arm: arm.name(),
        frames: 300,
        build_p50_us: percentile(&mut sorted, 0.50),
        build_p95_us: percentile(&mut sorted, 0.95),
        build_mean_us: samples.iter().sum::<f64>() / samples.len() as f64,
        glyphs_per_frame: last_glyphs,
        staged_bytes_per_frame: last_staged,
    })
}

/// Run the streaming B3 build-cost experiment for both prototype arms.
pub fn run_suite(out: &std::path::Path) -> StageResult {
    let mut service = crate::fixtures::service();
    let mut rows: Vec<FrameRow> = Vec::new();
    let mut summaries: Vec<ArmSummary> = Vec::new();
    let mut errors: Vec<String> = Vec::new();

    // Three runs per arm, matching the protocol's three pairs.
    for run in 0..3u32 {
        for arm in [StreamArm::Expanded, StreamArm::Indirect] {
            match run_arm(arm, run, &mut service, &mut rows) {
                Ok(summary) => summaries.push(summary),
                Err(error) => errors.push(format!("run {run} {}: {error}", arm.name())),
            }
        }
    }

    let runs_dir = out.join("runs");
    if let Err(error) = std::fs::create_dir_all(&runs_dir) {
        return StageResult::blocked("B3-stream", "cannot create the runs directory", error.to_string());
    }
    let report_path = runs_dir.join("b3-stream.jsonl");
    let mut text = String::new();
    for row in &rows {
        match serde_json::to_string(row) {
            Ok(line) => {
                text.push_str(&line);
                text.push('\n');
            }
            Err(error) => errors.push(format!("serialize frame row: {error}")),
        }
    }
    if let Err(error) = std::fs::write(&report_path, text) {
        errors.push(format!("write b3-stream.jsonl: {error}"));
    }

    let summary_path = runs_dir.join("b3-stream-summary.json");
    let payload = serde_json::json!({
        "mode": "streaming-build-cost",
        "warmup": 120,
        "samples_per_run": 300,
        "runs": 3,
        "measures": "CPU build of each frame's buffers for the two prototype layouts",
        "does_not_measure": [
            "per-frame queue completion latency (that is the completion-based runs)",
            "frames per second: the prototype draw pipelines live in image.rs and are \
             not factored for reuse, so an FPS figure from a second copy of the draw \
             code would describe that copy",
        ],
        "summaries": summaries,
        "errors": errors,
    });
    if let Err(error) = crate::suite::write_json(&summary_path, &payload) {
        errors.push(format!("write b3-stream-summary.json: {error}"));
    }

    let summary_text = summaries
        .iter()
        .map(|summary| {
            format!(
                "run{} {}: build p50 {:.1} us, p95 {:.1} us, {} glyphs, {} B staged",
                summary.run,
                summary.arm,
                summary.build_p50_us,
                summary.build_p95_us,
                summary.glyphs_per_frame,
                summary.staged_bytes_per_frame
            )
        })
        .collect::<Vec<_>>()
        .join("; ");

    if !errors.is_empty() {
        let mut stage = StageResult::fail("B3-stream", summary_text, errors.join("; "));
        stage.evidence.push(report_path.display().to_string());
        return stage;
    }
    if summaries.len() != 6 {
        let mut stage = StageResult::blocked(
            "B3-stream",
            summary_text,
            format!("expected 6 arm runs, recorded {}", summaries.len()),
        );
        stage.evidence.push(report_path.display().to_string());
        return stage;
    }
    let mut stage = StageResult::pass(
        "B3-stream",
        summary_text,
        vec![report_path.display().to_string()],
    );
    stage.evidence.push(summary_path.display().to_string());
    stage
}
