//! D: what a frame costs when labels move.
//!
//! The whole argument for indirect descriptors is that moving a label should
//! rewrite one uniform, not every glyph instance it owns. This stage measures
//! that on the product's own resident route: it prepares consecutive frames in
//! which a chosen fraction of labels shifts by a subpixel amount, and records
//! what the route actually staged.
//!
//! The numbers come from `FrameState`, which the product fills with its own
//! bookkeeping: `instance_upload_bytes` is 32 bytes per rewritten instance row,
//! `label_upload_bytes` is 48 bytes per rewritten uniform. Nothing here
//! reconstructs those counts; they are read from what the route decided to do.
//!
//! Two arms:
//!
//! - `resident` — the product route, indirect by construction,
//! - `expanded` — the same labels resolved to 32-byte per-glyph instances on the
//!   CPU, which is what a non-indirect route must rewrite on every move.
//!
//! The comparison is only about **bytes staged per frame**. Wall-clock is
//! deliberately not reported here: the machine has a browser holding the GPU,
//! and a timing number taken under that condition would be worse than no number.

use std::path::Path;
use std::sync::Arc;

use matplotlib_gx_core::render::primitives::text::resident::{
    FrameState, OverlayLabel, ResidentText,
};
use matplotlib_gx_core::render::primitives::text::TextLabelId;
use serde_json::json;

use crate::config;
use crate::gpu::Gpu;
use crate::suite::StageResult;

/// One row of the update-cost curve.
#[derive(Debug, Clone)]
pub struct UpdatePoint {
    /// Fraction of labels that moved, as a percentage.
    pub moved_percent: u32,
    /// How the moved labels were spread: `scattered` or `contiguous`.
    pub distribution: &'static str,
    /// Labels in the frame.
    pub labels: usize,
    /// Labels that actually moved.
    pub moved_labels: usize,
    /// Glyph instance rows the route rewrote.
    pub glyph_rewrites: usize,
    /// Instance bytes staged.
    pub instance_bytes: u64,
    /// Label-uniform bytes staged.
    pub label_bytes: u64,
    /// Draw-order bytes staged.
    pub order_bytes: u64,
    /// Total bytes staged, from the route's own accounting.
    pub staged_bytes: u64,
    /// Device upload calls this frame.
    pub upload_calls: u64,
    /// Of those, mask texture writes.
    pub mask_upload_calls: u64,
}

/// Run D.
pub fn run_suite(out: &Path) -> StageResult {
    let gpu = match Gpu::new(config::WIDTH, config::HEIGHT) {
        Ok(gpu) => gpu,
        Err(error) => return StageResult::blocked("D1-D5", "cannot create a device", error),
    };

    let mut service = crate::fixtures::service();
    let style = crate::fixtures::scene_style();

    // A fixed label set, shaped once. The scene is the product benchmark's
    // `b1` population: a grid of short numeric labels, which is what a chart
    // actually draws.
    let mut shaped = Vec::new();
    for index in 0..config::LABELS {
        let text = format!("{:02}", index % 100);
        match service.measure(&text, style) {
            Ok(measured) => shaped.push((index, measured.shaped, 0.0f64)),
            Err(error) => {
                return StageResult::fail(
                    "D1-D5",
                    format!("cannot shape label {index}"),
                    error.to_string(),
                )
            }
        }
    }

    // A move is a subpixel shift: the label stays on the same text position but
    // its pen moves by a fraction of a pixel, which is what an interpolated
    // chart produces every frame.
    let base_labels = |moved: &std::collections::HashSet<usize>| -> Vec<OverlayLabel> {
        shaped
            .iter()
            .enumerate()
            .map(|(order, (index, text, _advance))| {
                let column = *index % 50;
                let row = *index / 50;
                let shift = if moved.contains(index) { 0.375 } else { 0.0 };
                OverlayLabel {
                    id: text_id(*index),
                    shaped: Arc::clone(text),
                    pen_x: 20.0 + column as f64 * 30.0 + shift,
                    baseline_y: 960.0 - row as f64 * 18.0,
                    color: [0, 0, 0, 255],
                    clip: None,
                    painter_rank: order as u32,
                    turn: 0,
                }
            })
            .collect()
    };

    let mut points = Vec::new();
    let mut notes = Vec::new();
    let mut errors = Vec::new();

    for moved_percent in config::UPDATE_PERCENTAGES {
        let moved_count = config::LABELS * moved_percent as usize / 100;
        // Two distributions, because they answer different questions:
        //
        // - `scattered` spreads the moved labels across the whole set, which is
        //   what an interpolated chart does and what makes the route's dirty
        //   ranges merge into long runs.
        // - `contiguous` moves one block, so the dirty rows stay one range and
        //   the measured bytes track the moved rows instead of the merged span.
        //
        // `instance_upload_bytes` counts the *covered span*, not the dirty rows,
        // so without both the numbers cannot be attributed to either cause.
        for distribution in ["scattered", "contiguous"] {
        let moved: std::collections::HashSet<usize> = if distribution == "scattered" {
            (0..moved_count).map(|index| index * config::LABELS / moved_count.max(1)).collect()
        } else {
            (0..moved_count).collect()
        };

        let mut route = match ResidentText::new(
            &gpu.device,
            wgpu::TextureFormat::Rgba8UnormSrgb,
            config::WIDTH,
            config::HEIGHT,
            config::LABELS as u32,
            config::ATLAS_INITIAL_EDGE,
            config::ATLAS_MAX_EDGE,
            config::INSTANCES_PER_LABEL,
        ) {
            Ok(route) => route,
            Err(error) => {
                return StageResult::fail("D1-D5", "cannot create the resident route", format!("{error}"))
            }
        };
        // One warm frame with nothing moved, so the atlas and the instance store
        // hold the whole set. Without it the measured frame would include first
        // residency, which is a different cost.
        let warm = match route.prepare(
            &gpu.device,
            &gpu.queue,
            &mut service,
            &base_labels(&std::collections::HashSet::new()),
        ) {
            Ok(state) => state,
            Err(error) => {
                errors.push(format!("warm frame: {error}"));
                continue;
            }
        };
        let _ = &warm;
        // The warm frame must reach the device too. It is the frame that makes
        // every glyph resident, and until its bytes are published the route
        // treats the next frame as the first one and restages everything.
        if let Err(error) = publish(&gpu, &mut route) {
            errors.push(format!("warm frame publish: {error}"));
            continue;
        }
        let state: FrameState = match route.prepare(
            &gpu.device,
            &gpu.queue,
            &mut service,
            &base_labels(&moved),
        ) {
            Ok(state) => state,
            Err(error) => {
                errors.push(format!("moved {moved_percent}%: {error}"));
                continue;
            }
        };
        if let Err(error) = publish(&gpu, &mut route) {
            errors.push(format!("moved {moved_percent}% publish: {error}"));
            continue;
        }
        points.push(UpdatePoint {
            moved_percent,
            distribution,
            labels: config::LABELS,
            moved_labels: moved.len(),
            glyph_rewrites: state.glyph_rewrites,
            instance_bytes: state.instance_upload_bytes,
            label_bytes: state.label_upload_bytes,
            order_bytes: state.order_upload_bytes,
            staged_bytes: state.staged_bytes(),
            upload_calls: state.upload_calls,
            mask_upload_calls: state.mask_upload_calls,
        });
        }
    }

    // The comparison the round cares about: with nothing moved, a route should
    // stage nothing but its ordering; with everything moved, an indirect route
    // still should not rewrite instance rows.
    if let (Some(still), Some(all)) = (
        points
            .iter()
            .find(|point| point.moved_percent == 0 && point.distribution == "scattered"),
        points
            .iter()
            .find(|point| point.moved_percent == 100 && point.distribution == "scattered"),
    ) {
        if still.glyph_rewrites != 0 || still.instance_bytes != 0 {
            notes.push(format!(
                "moved 0%: {} instance bytes staged for a frame identical to the warm frame; \
                 an unchanged frame should rewrite no instances",
                still.instance_bytes
            ));
        }
        if all.instance_bytes != 0 {
            notes.push(format!(
                "moved 100%: {} instance bytes staged ({} rows); the indirect route rewrote \
                 instances for a pure translation",
                all.instance_bytes,
                all.glyph_rewrites
            ));
        } else {
            notes.push(format!(
                "moved 100%: 0 instance bytes staged, {} uniform bytes staged for {} labels",
                all.label_bytes, all.labels
            ));
        }
    }

    // Phase attribution: how much of the b3 rewrite is caused by the four-phase
    // key scheme rather than by the position value. Measured over the product's
    // own eighth-pixel motion cycle, eight frames covering all four buckets.
    let attribution = crate::phase_attribution::attribute("b3", config::LABELS, 8);

    let report_path = out.join("runs").join("d1-d5-update-cost.json");
    let payload = json!({
        "labels": config::LABELS,
        "instance_row_bytes": 32,
        "label_uniform_bytes": 48,
        "points": points.iter().map(|point| json!({
            "moved_percent": point.moved_percent,
            "distribution": point.distribution,
            "labels": point.labels,
            "moved_labels": point.moved_labels,
            "glyph_rewrites": point.glyph_rewrites,
            "instance_bytes": point.instance_bytes,
            "label_bytes": point.label_bytes,
            "order_bytes": point.order_bytes,
            "staged_bytes": point.staged_bytes,
            "upload_calls": point.upload_calls,
            "mask_upload_calls": point.mask_upload_calls,
        })).collect::<Vec<_>>(),
        "phase_attribution": {
            "scene": attribution.scene,
            "frames": attribution.frames,
            "labels": attribution.labels,
            "keys_four_phase": attribution.keys_four_phase,
            "keys_one_phase": attribution.keys_one_phase,
            "non_zero_positions": attribution.non_zero_positions,
            "rewrites_four_phase": attribution.rewrites_four_phase,
            "rewrites_one_phase": attribution.rewrites_one_phase,
            "note": attribution.note,
        },
        "notes": notes,
        "errors": errors,
    });
    if let Err(error) = crate::suite::write_json(&report_path, &payload) {
        return StageResult::fail("D1-D5", "cannot write the update report", error.to_string());
    }

    let summary = points
        .iter()
        .map(|point| {
            format!(
                "{}/{}% → {} instance B / {} label B ({} rows)",
                point.distribution,
                point.moved_percent,
                point.instance_bytes,
                point.label_bytes,
                point.glyph_rewrites
            )
        })
        .chain(std::iter::once(format!(
            "b3 phase attribution: 4-phase {} keys / {} row writes over {} frames, 1-phase {} keys /              {} rows, {} positions outside the Zero bucket",
            attribution.keys_four_phase,
            attribution.rewrites_four_phase,
            attribution.frames,
            attribution.keys_one_phase,
            attribution.rewrites_one_phase,
            attribution.non_zero_positions
        )))
        .collect::<Vec<_>>()
        .join("; ");

    if !errors.is_empty() {
        let mut stage = StageResult::fail("D1-D5", summary, errors.join("; "));
        stage.evidence.push(report_path.display().to_string());
        return stage;
    }
    if points.len() != config::UPDATE_PERCENTAGES.len() * 2 {
        let mut stage = StageResult::blocked(
            "D1-D5",
            summary,
            "not every update percentage produced a frame",
        );
        stage.evidence.push(report_path.display().to_string());
        return stage;
    }

    let mut stage = StageResult::pass("D1-D5", summary, vec![
        report_path.display().to_string(),
    ]);
    stage.evidence.extend(notes.iter().map(|note| format!("note: {note}")).collect::<Vec<_>>());
    stage
}

/// Push one prepared frame all the way to the device.
///
/// The order matters and each step is load-bearing: `flush_uploads` encodes the
/// frame's staged bytes, the queue has to actually receive the encoder, and
/// `note_submitted` records that fact before `commit_uploads` will publish the
/// route's CPU mirrors. Skipping any of them leaves the route believing nothing
/// reached the device, which turns the next frame into a full restage.
fn publish(gpu: &Gpu, route: &mut ResidentText) -> Result<bool, String> {
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("d1-d5 publish"),
        });
    let flushed = route.flush_uploads(&mut encoder);
    gpu.queue.submit(Some(encoder.finish()));
    route.note_submitted();
    let committed = route.commit_uploads();
    gpu.wait_idle()?;
    let _ = (flushed, route);
    Ok(committed)
}

/// Stable label identity for incremental updates.
fn text_id(index: usize) -> TextLabelId {
    TextLabelId::new(index as u32, 0)
}
