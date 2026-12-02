//! Pixel-level check that a label comes back to the same image after it has been
//! changed and restored.
//!
//! The lifecycle suite answered this at the bookkeeping layer: `ensure` returns
//! the resident slot untouched, `discard_unuploaded` removes what an aborted frame
//! reserved, a reused slot mints a new generation. None of that says the pixels
//! come back, and this round's question -- "does it still draw right after a
//! restore" -- is a pixel question.
//!
//! The method is deliberately the strictest one available: render the original
//! labels, run the change/restore sequence against the *same* renderer and atlas,
//! render again, and require byte equality. A difference proves the restore path
//! leaves state behind. Because the reference and the candidate come from the
//! same renderer, no cross-route difference (antialiasing, sRGB, sampling) can
//! produce a false positive.
//!
//! Every step of the task book's script is covered, in its order: stable frame,
//! recolour, whole-pixel move, subpixel move, retype, restore.

use serde::Serialize;

use crate::config;
use crate::fixtures::{self, ImageLabel};
use crate::gpu::Gpu;
use crate::gpu::{ink_bbox, ImageDiff};

/// One step of the script and what it cost in pixels.
#[derive(Debug, Clone, Serialize)]
pub struct RestoreStep {
    /// Script step name.
    pub step: &'static str,
    /// What the step did to the labels.
    pub action: &'static str,
    /// Pixels that differ from the original image.
    pub differing_pixels: u32,
    /// Largest per-channel absolute difference.
    pub max_abs_diff: u8,
    /// Ink box of this step's image.
    pub ink: Option<[u32; 4]>,
    /// Whether this step is required to match the original exactly.
    pub must_match_original: bool,
    /// Whether it did.
    pub matches_original: bool,
    /// Product counters read back after this step, when available.
    pub glyph_rewrites: Option<usize>,
    /// Atlas size after the step.
    pub atlas_size: Option<u32>,
    /// Pixels that differ from a cold render of the same input.
    pub differing_from_cold: u32,
    /// Pixels that differ from the script's first frame.
    pub differing_from_original: u32,
}

/// The whole restore run.
#[derive(Debug, Clone, Serialize)]
pub struct RestoreReport {
    pub cell: String,
    pub labels: usize,
    /// Pixels of the original image, kept so "zero ink" is visible.
    pub original_ink: Option<[u32; 4]>,
    pub steps: Vec<RestoreStep>,
    pub notes: Vec<String>,
    pub errors: Vec<String>,
}

/// Build the fixed label population this check uses.
///
/// A small population on purpose: the question is whether the restore path is
/// exact, and a small set makes every label individually verifiable in the pixel
/// comparison while keeping the round trip fast enough to run on every step.
fn population() -> Vec<ImageLabel> {
    let texts = match std::env::var("GX_RESTORE_TEXTS").as_deref() {
        Ok("simple") => vec!["00", "12", "34", "56", "78"],
        _ => vec!["00", "12", "x²+y²=1", "sin(x)", "坐标轴X"],
    };
    let style = fixtures::scene_style();
    let mut labels = Vec::new();
    for (index, text) in texts.iter().enumerate() {
        labels.push(ImageLabel {
            text: (*text).to_string(),
            pen_x: 20.0 + index as f64 * 260.0,
            baseline_y: 960.0 - (index / 3) as f64 * 60.0,
            style,
            clip: None,
            color: [0, 0, 0, 255],
        });
    }
    labels
}

/// Apply one script step, returning the labels that step renders.
///
/// Cloning the base set each time keeps the steps independent: a step cannot
/// inherit a mutation from the one before it, which is what makes "restore" a
/// real restore rather than an accident of ordering.
fn step_labels(base: &[ImageLabel], step: &str) -> Vec<ImageLabel> {
    let mut labels = base.to_vec();
    match step {
        "recolour" => {
            // A real colour change. `pen_x += 0.0` is not a recolour and produced
            // a step that could not have changed the image even in principle.
            for label in &mut labels {
                label.color = [200, 30, 30, 255];
            }
        }
        "pan_integer" => {
            for label in &mut labels {
                label.pen_x += 1.0;
            }
        }
        "pan_subpixel" => {
            for label in &mut labels {
                label.pen_x += 0.375;
            }
        }
        "retype" => {
            for (index, label) in labels.iter_mut().enumerate() {
                label.text = format!("{}", 100 + index);
            }
        }
        _ => {}
    }
    labels
}

/// The background the resident image is composited onto, used by the ink box.
const BACKGROUND: [u8; 4] = [255, 255, 255, 255];

/// Run the change/restore script and compare every step against the original.
pub fn run_suite(out: &std::path::Path) -> crate::suite::StageResult {
    let gpu = match Gpu::new(config::WIDTH, config::HEIGHT) {
        Ok(gpu) => gpu,
        Err(error) => return crate::suite::StageResult::blocked("L7", "cannot create a device", error),
    };
    let mut service = fixtures::service();
    let base = population();
    let cell = "restore-5-labels".to_string();
    let mut report = RestoreReport {
        cell: cell.clone(),
        labels: base.len(),
        original_ink: None,
        steps: Vec::new(),
        notes: vec![
            "Reference and candidates come from the same renderer instance, so no \
             cross-route difference can fake a mismatch."
                .into(),
            "A step marked must_match_original is compared byte for byte with the \
             original image."
                .into(),
        ],
        errors: Vec::new(),
    };

    // Two renderers on purpose:
    //
    // - `sequence` keeps its resident state across the script, which is what the
    //   restore question is about;
    // - `reference` is rebuilt for every step and draws the same labels once.
    //
    // Comparing a step against the sequence's own first frame would conflate two
    // questions: "did the restore come back" and "did the incremental update draw
    // the same thing a cold draw would". A recolour or a pan *should* differ from
    // the first frame, so each step is checked against a cold render of its own
    // input, and only the final restore is checked against the original.
    let mut sequence = match crate::image::ResidentArm::new() {
        Ok(arm) => arm,
        Err(error) => {
            return crate::suite::StageResult::blocked("L7", "cannot build the resident arm", error)
        }
    };

    let width = config::WIDTH;
    let height = config::HEIGHT;
    let original = match sequence.draw(&gpu, &mut service, &base) {
        Ok(pixels) => pixels,
        Err(error) => {
            report.errors.push(format!("original: {error}"));
            Vec::new()
        }
    };
    report.original_ink = ink_bbox(&original, width, height, BACKGROUND);

    for (step, action, must_match_original) in [
        ("stable", "the original labels, unchanged", true),
        ("recolour", "every label recoloured", false),
        ("pan_integer", "every label moved one whole pixel", false),
        ("pan_subpixel", "every label moved 0.375 px", false),
        ("retype", "every label given new text", false),
        ("restore", "the original label set again", true),
    ] {
        let labels = step_labels(&base, step);
        let pixels = match sequence.draw(&gpu, &mut service, &labels) {
            Ok(pixels) => pixels,
            Err(error) => {
                report.errors.push(format!("{step}: {error}"));
                continue;
            }
        };
        // A cold render of the same input, from a renderer that has never seen
        // any other frame.
        let cold = match crate::image::ResidentArm::new()
            .and_then(|mut fresh| fresh.draw(&gpu, &mut service, &labels))
        {
            Ok(pixels) => pixels,
            Err(error) => {
                report.errors.push(format!("{step} cold: {error}"));
                continue;
            }
        };
        let against_cold = match ImageDiff::compare(&cold, &pixels, width, height) {
            Ok(diff) => diff,
            Err(error) => {
                report.errors.push(format!("{step} cold compare: {error}"));
                continue;
            }
        };
        let against_original = match ImageDiff::compare(&original, &pixels, width, height) {
            Ok(diff) => diff,
            Err(error) => {
                report.errors.push(format!("{step} original compare: {error}"));
                continue;
            }
        };
        // The step is judged against whatever it is supposed to match: its own
        // cold render for a content change, the first frame for the restore.
        let (differing, worst) = if must_match_original {
            (against_original.differing_pixels, against_original.max_abs_diff)
        } else {
            (against_cold.differing_pixels, against_cold.max_abs_diff)
        };
        let ink = ink_bbox(&pixels, width, height, BACKGROUND);
        if let Err(error) = crate::gpu::write_png(
            &out.join("images").join(format!("l7-{step}.png")),
            &pixels,
            width,
            height,
        ) {
            report.errors.push(format!("{step} png: {error}"));
        }
        report.steps.push(RestoreStep {
            step,
            action,
            differing_pixels: u32::try_from(differing).unwrap_or(u32::MAX),
            max_abs_diff: worst,
            ink,
            must_match_original,
            matches_original: differing == 0,
            glyph_rewrites: None,
            atlas_size: None,
            differing_from_cold: u32::try_from(against_cold.differing_pixels).unwrap_or(u32::MAX),
            differing_from_original: u32::try_from(against_original.differing_pixels)
                .unwrap_or(u32::MAX),
        });
    }

    let report_path = out.join("runs").join("l7-restore.json");
    let payload = match serde_json::to_value(&report) {
        Ok(value) => value,
        Err(error) => {
            return crate::suite::StageResult::fail(
                "L7",
                "the restore report cannot be serialised",
                error.to_string(),
            )
        }
    };
    if let Err(error) = crate::suite::write_json(&report_path, &payload) {
        return crate::suite::StageResult::fail("L7", "cannot write the report", error.to_string());
    }

    let summary = report
        .steps
        .iter()
        .map(|step| {
            format!(
                "{}: {} px differ{}",
                step.step,
                step.differing_pixels,
                if step.matches_original { "" } else { " (MISMATCH)" }
            )
        })
        .collect::<Vec<_>>()
        .join("; ");

    if !report.errors.is_empty() {
        let mut stage = crate::suite::StageResult::fail("L7", summary, report.errors.join("; "));
        stage.evidence.push(report_path.display().to_string());
        return stage;
    }
    if report.steps.is_empty() {
        return crate::suite::StageResult::blocked("L7", summary, "no step produced an image");
    }
    // A blank image matches every other blank image, so "0 pixels differ" alone
    // would pass a renderer that draws nothing. The original must have ink and
    // must cover far less than the whole canvas; anything else is a failed
    // render being reported as agreement, which is the same mistake as comparing
    // against a PNG that was never written.
    let canvas_area = u64::from(config::WIDTH) * u64::from(config::HEIGHT);
    let ink_area = report.original_ink.map(|ink| {
        u64::from(ink[2].saturating_sub(ink[0]) + 1) * u64::from(ink[3].saturating_sub(ink[1]) + 1)
    });
    let ink_is_plausible = match ink_area {
        // A five-label row of text covers a band, never the whole canvas.
        Some(area) => area > 0 && area < canvas_area / 2,
        None => false,
    };
    if !ink_is_plausible {
        let mut stage = crate::suite::StageResult::fail(
            "L7",
            summary,
            format!(
                "the reference image has no usable ink (ink box {:?}), so equal images prove                  nothing: the renderer drew nothing and every step trivially matched",
                report.original_ink
            ),
        );
        stage.evidence.push(report_path.display().to_string());
        return stage;
    }
    let failed: Vec<&RestoreStep> = report
        .steps
        .iter()
        .filter(|step| step.must_match_original && !step.matches_original)
        .collect();
    if !failed.is_empty() {
        let detail = failed
            .iter()
            .map(|step| format!("{} differs by {} px", step.step, step.differing_pixels))
            .collect::<Vec<_>>()
            .join("; ");
        let mut stage = crate::suite::StageResult::fail(
            "L7",
            summary,
            format!("a restored label did not come back to its original pixels: {detail}"),
        );
        stage.evidence.push(report_path.display().to_string());
        return stage;
    }
    crate::suite::StageResult::pass(
        "L7",
        summary,
        vec![report_path.display().to_string()],
    )
}

/// Minimal check: clear the target and read it back, without drawing anything.
///
/// If this is not white, the black frames above are a clear/read problem and have
/// nothing to do with text.
pub fn probe_clear(out: &std::path::Path) -> Result<[u8; 4], String> {
    let gpu = Gpu::new(config::WIDTH, config::HEIGHT)?;
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("clear only"),
        });
    gpu.clear_target(&mut encoder);
    gpu.queue.submit(Some(encoder.finish()));
    let pixels = gpu.read_target()?;
    std::fs::create_dir_all(out).map_err(|error| format!("create dir: {error}"))?;
    crate::gpu::write_png(&out.join("clear-only.png"), &pixels, config::WIDTH, config::HEIGHT)
        .map_err(|error| format!("write png: {error}"))?;
    Ok([pixels[0], pixels[1], pixels[2], pixels[3]])
}
