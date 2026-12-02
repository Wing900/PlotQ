//! Read-only diagnosis of the resident-vs-T3 pixel mismatch.
//!
//! `tests/unit/gx_resident_parameter_frames.rs` asserts that a resident frame
//! draws exactly what the T3 reference draws. On this machine it fails at
//! `step 0` — the *first appearance* of a label, before any incremental-update
//! shortcut is involved — reporting `175 pixels differ from T3, worst channel
//! 255` for `pen_x=30 baseline_y=50 color=[0,0,0,255]`.
//!
//! This stage reproduces that single step outside the product's test harness and
//! reports, per arm, the ink bounding box and the inked-pixel count. Those two
//! numbers separate failures that look identical from the pixel-diff alone:
//!
//! * boxes at different places → the arms disagree about *where* the text goes;
//! * same box, different ink count → they agree on the place and disagree on
//!   *what* is drawn (raster or coverage);
//! * one box empty → that arm drew nothing at all.
//!
//! Nothing here writes to the product's sources; the only product calls are the
//! ones the product's own tests make.

use std::sync::Arc;

use matplotlib_gx_core::render::primitives::text::resident::{OverlayLabel, ResidentText};
use matplotlib_gx_core::render::primitives::text::{
    GlyphonPlacement, TextBatchRequest, TextLabelId, TextLabelSpec,
};
use matplotlib_gx_core::render::{Antialiasing, OffscreenRenderer, RendererConfig, TARGET_FORMAT};
use matplotlib_gx_core::text::{TextLimits, TextService, TextStyle, TextWrap};

const WIDTH: u32 = 256;
const HEIGHT: u32 = 128;

/// The input the product test fails on.
const TEXT: &str = "1234";
const PEN_X: f64 = 30.0;
const BASELINE_Y: f64 = 50.0;
const COLOR: [u8; 4] = [0, 0, 0, 255];

fn style() -> TextStyle {
    TextStyle {
        font_size_pt: 10.0,
        dpi: 100.0,
        weight: 400,
        italic: false,
        wrap: TextWrap::None,
    }
}

fn renderer() -> Result<OffscreenRenderer, String> {
    OffscreenRenderer::new(RendererConfig {
        width: WIDTH,
        height: HEIGHT,
        background_srgb8: [255, 255, 255, 255],
        antialiasing: Antialiasing::None,
        ..RendererConfig::default()
    })
    .map_err(|error| format!("renderer: {error}"))
}

/// Ink box and inked-pixel count over a white background.
fn ink(pixels: &[u8]) -> (Option<(u32, u32, u32, u32)>, usize) {
    let mut min_x = u32::MAX;
    let mut min_y = u32::MAX;
    let mut max_x = 0;
    let mut max_y = 0;
    let mut count = 0usize;
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let offset = ((y * WIDTH + x) * 4) as usize;
            if offset + 4 > pixels.len() {
                continue;
            }
            let pixel = &pixels[offset..offset + 4];
            if pixel[0] != 255 || pixel[1] != 255 || pixel[2] != 255 {
                count += 1;
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
    }
    if count == 0 {
        (None, 0)
    } else {
        (Some((min_x, min_y, max_x, max_y)), count)
    }
}

fn clear_to_white(encoder: &mut ::wgpu::CommandEncoder, view: &::wgpu::TextureView, label: &str) {
    let _clear = encoder.begin_render_pass(&::wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(::wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: ::wgpu::Operations {
                load: ::wgpu::LoadOp::Clear(::wgpu::Color::WHITE),
                store: ::wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
}

/// The T3 arm: `glyphon` through the product's text batch path.
fn draw_t3(service: &mut TextService) -> Result<Vec<u8>, String> {
    let mut renderer = renderer()?;
    renderer
        .init_text()
        .map_err(|error| format!("t3 init: {error}"))?;
    let (shaped, _) = service
        .measure_handle(TEXT, style())
        .map_err(|error| format!("t3 shape: {error}"))?;
    let request = TextBatchRequest {
        labels: vec![TextLabelSpec {
            id: TextLabelId::new(0, 0),
            shaped: Arc::clone(&shaped),
            placement: GlyphonPlacement::from_gx_baseline(
                PEN_X,
                BASELINE_Y,
                shaped.metrics.ascent_px,
                HEIGHT,
            ),
            color: COLOR,
            rotation_degrees: 0.0,
            visible: true,
            clip: None,
            painter_rank: 0,
        }],
        target_width_px: WIDTH,
        target_height_px: HEIGHT,
    };
    let mut batch = renderer
        .prepare_text_batch(service, request)
        .map_err(|error| format!("t3 prepare: {error:?}"))?;
    let mut encoder = renderer
        .device()
        .create_command_encoder(&::wgpu::CommandEncoderDescriptor {
            label: Some("diagnose t3"),
        });
    clear_to_white(&mut encoder, renderer.target_view(), "diagnose t3 clear");
    renderer
        .encode_text_batch_into(&mut batch, &mut encoder)
        .map_err(|error| format!("t3 encode: {error}"))?;
    renderer
        .submit(encoder)
        .map_err(|error| format!("t3 submit: {error}"))?;
    batch
        .commit_after_encode()
        .map_err(|error| format!("t3 commit: {error}"))?;
    Ok(renderer
        .readback()
        .map_err(|error| format!("t3 readback: {error}"))?
        .rgba)
}

/// The resident arm, driven through the same low-level sequence the product
/// test uses.
fn draw_resident(service: &mut TextService) -> Result<(Vec<u8>, String), String> {
    let mut renderer = renderer()?;
    let device = renderer.device().clone();
    let queue = renderer.queue().clone();
    let mut overlay = ResidentText::new(&device, TARGET_FORMAT, WIDTH, HEIGHT, 8, 512, 2048, 8)
        .map_err(|error| format!("overlay: {error:?}"))?;
    let shaped = service
        .measure(TEXT, style())
        .map_err(|error| format!("resident measure: {error}"))?
        .shaped;
    // The product test passes `clip: None`. A6 showed the open bound arrives at
    // the fragment stage as NaN; if that NaN also reaches the vertex stage, the
    // quad degenerates and the GPU drops it silently. `GX_DIAG_CLIP=1` swaps in a
    // closed rectangle over the whole target to tell those two apart.
    let clip = if std::env::var_os("GX_DIAG_CLIP").is_some() {
        Some(
            matplotlib_gx_core::render::primitives::text::ClipRect {
                left_px: 0.0,
                top_px: f64::from(HEIGHT),
                width_px: f64::from(WIDTH),
                height_px: f64::from(HEIGHT),
            },
        )
    } else {
        None
    };
    let label = OverlayLabel {
        id: TextLabelId::new(0, 0),
        shaped,
        pen_x: PEN_X,
        baseline_y: BASELINE_Y,
        color: COLOR,
        clip,
        painter_rank: 0,
        turn: 0,
    };
    let mut service_copy = TextService::new(&crate::fixtures::manifest(), TextLimits::default())
        .map_err(|error| format!("service: {error}"))?;
    let state = overlay
        .prepare(&device, &queue, &mut service_copy, &[label])
        .map_err(|error| format!("resident prepare: {error:?}"))?;
    let summary = format!(
        "labels={} instances={} rewrites={} mask_bytes={} upload_calls={}",
        state.labels,
        state.instance_count,
        state.glyph_rewrites,
        state.mask_bytes,
        state.upload_calls
    );

    let mut encoder = device.create_command_encoder(&::wgpu::CommandEncoderDescriptor {
        label: Some("diagnose resident"),
    });
    clear_to_white(
        &mut encoder,
        renderer.target_view(),
        "diagnose resident clear",
    );
    let bindings = overlay.bindings(&device, &queue);
    let outcome = overlay.flush_uploads(&mut encoder);
    renderer.encode_resident_text_into(&overlay, &bindings, &mut encoder);
    queue.submit([encoder.finish()]);
    overlay.note_submitted();
    overlay.commit_uploads();
    overlay.after_submit(&queue);
    let pixels = renderer
        .readback()
        .map_err(|error| format!("resident readback: {error}"))?
        .rgba;
    Ok((pixels, format!("{summary} flush={outcome:?}")))
}

/// Run the diagnosis as a suite stage.
///
/// The verdict is `FAIL` when the two arms disagree, because that is what the
/// product's own test reports and this stage exists to explain it, not to
/// contradict it. It becomes `PASS` only if the two arms agree, which would mean
/// the failure depends on something the product test does that this stage does
/// not.
pub fn run(out: &std::path::Path) -> crate::suite::StageResult {
    let mut service = match TextService::new(&crate::fixtures::manifest(), TextLimits::default()) {
        Ok(service) => service,
        Err(error) => {
            return crate::suite::StageResult::blocked(
                "L8",
                "cannot load fixture fonts",
                error.to_string(),
            )
        }
    };

    let (resident, summary) = match draw_resident(&mut service) {
        Ok(result) => result,
        Err(error) => return crate::suite::StageResult::blocked("L8", "resident arm failed", error),
    };
    let reference = match draw_t3(&mut service) {
        Ok(pixels) => pixels,
        Err(error) => return crate::suite::StageResult::blocked("L8", "t3 arm failed", error),
    };

    let (resident_box, resident_ink) = ink(&resident);
    let (t3_box, t3_ink) = ink(&reference);
    let mut differing = 0usize;
    let mut worst = 0u8;
    for (a, b) in reference.chunks_exact(4).zip(resident.chunks_exact(4)) {
        if a != b {
            differing += 1;
            for (x, y) in a.iter().zip(b.iter()) {
                worst = worst.max(x.abs_diff(*y));
            }
        }
    }

    if let Err(error) = crate::gpu::write_png(
        &out.join("images").join("l8-resident.png"),
        &resident,
        WIDTH,
        HEIGHT,
    ) {
        eprintln!("diagnose png resident: {error}");
    }
    if let Err(error) = crate::gpu::write_png(
        &out.join("images").join("l8-t3.png"),
        &reference,
        WIDTH,
        HEIGHT,
    ) {
        eprintln!("diagnose png t3: {error}");
    }

    let record = serde_json::json!({
        "input": { "text": TEXT, "pen_x": PEN_X, "baseline_y": BASELINE_Y, "color": COLOR },
        "resident": { "summary": summary, "ink_box": resident_box, "ink_pixels": resident_ink },
        "t3": { "ink_box": t3_box, "ink_pixels": t3_ink },
        "differing_pixels": differing,
        "worst_channel": worst,
        "product_test_reports": { "differing_pixels": 175, "worst_channel": 255 },
    });
    if let Err(error) = crate::suite::write_json(&out.join("runs").join("l8-diagnose.json"), &record)
    {
        return crate::suite::StageResult::blocked("L8", "cannot write diagnosis", error);
    }

    eprintln!("RESIDENT ink box {resident_box:?}, {resident_ink} px");
    eprintln!("T3       ink box {t3_box:?}, {t3_ink} px");
    eprintln!("differing {differing} px, worst channel {worst}");

    let detail = format!(
        "resident ink {resident_ink} px at {resident_box:?}; T3 ink {t3_ink} px at {t3_box:?}; \
         {differing} px differ, worst channel {worst}"
    );
    if differing == 0 {
        crate::suite::StageResult::pass("L8", detail, Vec::new())
    } else {
        crate::suite::StageResult::fail(
            "L8",
            detail,
            "the two arms disagree outside the product test harness too",
        )
    }
}
