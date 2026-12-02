//! Acceptance for `tmp/gx-t4-t6/root-performance-fix-01.md` batch one.
//!
//! The batch added a parameter-only frame path: when a frame keeps the same
//! label ids, the same `Arc` shaped text, turn 0 everywhere, and moves each
//! label by a finite *integer* offset, it rewrites label uniforms only — no glyph
//! key generation, no raster lookup, no instance diff.
//!
//! That is a performance shortcut, so it has to prove two separate things and
//! this file keeps them apart:
//!
//! * **Pixels** — the shortcut draws what the full path draws. Verified against
//!   the T3 reference, which is a different renderer (`glyphon` + `CustomGlyph`)
//!   and so cannot share a bug with the resident path.
//! * **Traffic** — the shortcut really avoids the work it claims to avoid:
//!   zero instance bytes, one uniform per label, correct byte counts.
//!
//! Plus the lifecycle cases the batch flagged as needing a real device: a newly
//! submitted batch must pin its own glyph references (a previous batch
//! completing must not release them), and abort must force a full re-send.

#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::sync::Arc;

use matplotlib_gx_core::render::primitives::text::resident::{
    LABEL_UNIFORM_BYTES, OverlayLabel, ResidentText,
};
use matplotlib_gx_core::render::primitives::text::{
    GlyphonPlacement, TextBatchRequest, TextLabelId, TextLabelSpec,
};
use matplotlib_gx_core::render::{OffscreenRenderer, RendererConfig};
use matplotlib_gx_core::text::{TextLimits, TextService, TextStyle, TextWrap};

#[path = "../fixtures/gx-t1-text/manifest.rs"]
mod manifest;

use matplotlib_gx_core::render::{Antialiasing, TARGET_FORMAT};

const WIDTH: u32 = 256;
const HEIGHT: u32 = 128;

fn gpu_enabled() -> bool {
    std::env::var("GX_GPU_TESTS").is_ok_and(|value| value == "1")
}

fn style() -> TextStyle {
    TextStyle {
        font_size_pt: 10.0,
        dpi: 100.0,
        weight: 400,
        italic: false,
        wrap: TextWrap::None,
    }
}

fn service() -> TextService {
    TextService::new(&manifest::latin_and_han(), TextLimits::default())
        .expect("fixture fonts must load")
}

fn renderer() -> OffscreenRenderer {
    OffscreenRenderer::new(RendererConfig {
        width: WIDTH,
        height: HEIGHT,
        background_srgb8: [255, 255, 255, 255],
        antialiasing: Antialiasing::None,
        ..RendererConfig::default()
    })
    .expect("adapter")
}

fn label(
    service: &mut TextService,
    slot: u32,
    text: &str,
    pen_x: f64,
    baseline_y: f64,
    color: [u8; 4],
) -> OverlayLabel {
    let shaped = service.measure(text, style()).expect("measure").shaped;
    OverlayLabel {
        id: TextLabelId::new(slot, 0),
        shaped,
        pen_x,
        baseline_y,
        color,
        clip: None,
        painter_rank: slot,
        rotation: matplotlib_gx_core::text::TextRotation::Quarter(0),
    }
otlib_gx_core::text::TextRotation::Quarter(0),
    }
}

/// Render one label through the T3 reference (glyphon + `CustomGlyph`).
///
/// Deliberately a separate renderer with its own text stack: if the resident
/// shortcut and T3 agreed because they shared code, this comparison would prove
/// nothing.
fn render_t3(
    service: &mut TextService,
    text: &str,
    pen_x: f64,
    baseline_y: f64,
    color: [u8; 4],
) -> Vec<u8> {
    let mut renderer = renderer();
    renderer.init_text().expect("text resources");
    let (shaped, _) = service.measure_handle(text, style()).expect("shape");
    let request = TextBatchRequest {
        labels: vec![TextLabelSpec {
            id: TextLabelId::new(0, 0),
            shaped: Arc::clone(&shaped),
            placement: GlyphonPlacement::from_gx_baseline(
                pen_x,
                baseline_y,
                shaped.metrics.ascent_px,
                HEIGHT,
            ),
            color,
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
        .expect("T3 prepares");
    let mut encoder = renderer.device().create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("t3 reference"),
    });
    // The T3 overlay loads the target because in a real frame the curves have
    // already written it; a fresh target has no earlier pass, so clear it or the
    // comparison reads uninitialised memory.
    {
        let _clear = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("t3 reference clear"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: renderer.target_view(),
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::WHITE),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
    }
    renderer
        .encode_text_batch_into(&mut batch, &mut encoder)
        .expect("T3 encodes");
    renderer.submit(encoder).expect("T3 submits");
    batch.commit_after_encode().expect("T3 commits");
    renderer.readback().expect("readback").rgba
}

/// Draw the currently prepared resident frame and return RGBA.
fn draw(renderer: &mut OffscreenRenderer, overlay: &mut ResidentText) -> Vec<u8> {
    let device = renderer.device().clone();
    let queue = renderer.queue().clone();
    let bindings = overlay.bindings(&device, &queue);
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("resident batch-one draw"),
    });
    {
        let _clear = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("resident batch-one clear"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: renderer.target_view(),
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::WHITE),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
    }
    // The frame's staged uploads ride in the same encoder as the draw. Without
    // this the transaction stays open and `commit_uploads` trips the debug
    // assertion `commit_compute without encode_compute_tracked`.
    let _outcome = overlay.flush_uploads(&mut encoder);
    renderer.encode_resident_text_into(overlay, &bindings, &mut encoder);
    queue.submit([encoder.finish()]);
    // Same confirmation the backend's submit performs, in the same order the
    // product path uses (see `draw_prepared` in gx_resident_overlay.rs).
    overlay.note_submitted();
    overlay.commit_uploads();
    overlay.after_submit(&queue);
    renderer.readback().expect("readback").rgba
}

/// Count pixels whose RGBA differs, and the worst single-channel delta.
fn compare(reference: &[u8], candidate: &[u8]) -> (usize, u8) {
    assert_eq!(
        reference.len(),
        candidate.len(),
        "both images must be the same size"
    );
    let mut differing = 0;
    let mut worst = 0u8;
    for (a, b) in reference.chunks_exact(4).zip(candidate.chunks_exact(4)) {
        if a != b {
            differing += 1;
            for (x, y) in a.iter().zip(b.iter()) {
                worst = worst.max(x.abs_diff(*y));
            }
        }
    }
    (differing, worst)
}

/// Inclusive-exclusive pixel rect around one label, clamped to the target.
fn label_rect(pen_x: f64) -> (u32, u32, u32, u32) {
    let left = (pen_x - 8.0).max(0.0) as u32;
    let right = ((pen_x + 80.0) as u32).min(WIDTH);
    (left, 0, right, HEIGHT)
}

/// Compare two RGBA images inside one rect only.
fn compare_region(
    reference: &[u8],
    candidate: &[u8],
    (x0, y0, x1, y1): (u32, u32, u32, u32),
) -> (usize, u8) {
    let mut differing = 0;
    let mut worst = 0u8;
    for y in y0..y1 {
        for x in x0..x1 {
            let at = ((y * WIDTH + x) * 4) as usize;
            let a = &reference[at..at + 4];
            let b = &candidate[at..at + 4];
            if a != b {
                differing += 1;
                for (p, q) in a.iter().zip(b.iter()) {
                    worst = worst.max(p.abs_diff(*q));
                }
            }
        }
    }
    (differing, worst)
}

fn ink_pixels(rgba: &[u8]) -> usize {
    rgba.chunks_exact(4)
        .filter(|px| px[0] < 200 || px[1] < 200 || px[2] < 200)
        .count()
}

// ── 1. Pixels: stable, integer move, recolour ─────────────────────────────

/// Every frame of a stable / move / recolour run must equal the T3 reference.
///
/// This is the acceptance the batch asked for first: pixels before timing. The
/// shortcut is allowed to exist only if it draws the same image as the full
/// path, so each frame is checked against an independently built reference
/// rather than against the previous resident frame (which would agree with
/// itself even if both were wrong).
#[test]
fn the_parameter_only_frames_draw_what_t3_draws() {
    if !gpu_enabled() {
        eprintln!("gx-gpu-tests=off: skipping parameter-frame pixel acceptance");
        return;
    }
    let text = "31415";
    let black = [0u8, 1, 2, 255];
    let red = [220u8, 0, 0, 255];

    // (description, pen_x, baseline_y, colour, expected path)
    let frames = [
        ("first appearance", 40.0, 60.0, black, Path::Full),
        ("stable repeat", 40.0, 60.0, black, Path::Stable),
        ("integer move +17 x", 57.0, 60.0, black, Path::Uniform),
        ("integer move -3 y", 57.0, 57.0, black, Path::Uniform),
        ("integer move both", 44.0, 71.0, black, Path::Uniform),
        ("recolour only", 44.0, 71.0, red, Path::Uniform),
        ("recolour + move", 60.0, 64.0, red, Path::Uniform),
    ];

    let mut service = service();
    let mut renderer = renderer();
    let device = renderer.device().clone();
    let queue = renderer.queue().clone();
    let mut overlay = ResidentText::new(&device, TARGET_FORMAT, WIDTH, HEIGHT, 8, 512, 2048, 8)
        .expect("overlay");

    for (index, (name, pen_x, baseline_y, color, expected)) in frames.iter().enumerate() {
        let label = label(&mut service, 0, text, *pen_x, *baseline_y, *color);
        let state = overlay
            .prepare(&device, &queue, &mut service, &[label])
            .unwrap_or_else(|error| panic!("frame {index} ({name}) must prepare: {error:?}"));

        // ── the shortcut really was (or was not) taken ──────────────────
        match expected {
            Path::Full => assert!(
                state.upload_calls > 0,
                "frame {index} ({name}): the first frame must stage real work"
            ),
            Path::Stable => assert_eq!(
                state.upload_calls, 0,
                "frame {index} ({name}): an unchanged frame stages nothing"
            ),
            Path::Uniform => {
                assert!(
                    state.instance_uploads.is_empty(),
                    "frame {index} ({name}): a parameter frame must rewrite no instance row"
                );
                assert_eq!(
                    state.glyph_rewrites, 0,
                    "frame {index} ({name}): a parameter frame must rewrite no glyph"
                );
                assert_eq!(
                    state.mask_bytes, 0,
                    "frame {index} ({name}): a parameter frame must stage no mask"
                );
                assert_eq!(
                    state.label_upload_bytes,
                    LABEL_UNIFORM_BYTES as u64,
                    "frame {index} ({name}): exactly one label uniform ({LABEL_UNIFORM_BYTES} B) must move"
                );
                assert_eq!(
                    state.label_uploads.len(),
                    1,
                    "frame {index} ({name}): one label changed, so one range"
                );
            }
        }

        let resident_px = draw(&mut renderer, &mut overlay);
        let reference_px = render_t3(&mut service, text, *pen_x, *baseline_y, *color);
        let (differing, worst) = compare(&reference_px, &resident_px);
        assert_eq!(
            differing, 0,
            "frame {index} ({name}): {differing} pixels differ from T3, worst channel {worst}; \
             pen_x={pen_x} baseline_y={baseline_y}"
        );
        assert!(
            ink_pixels(&resident_px) > 20,
            "frame {index} ({name}): the frame drew no ink, so agreeing with a blank image means nothing"
        );
    }
}

/// Which route a frame is expected to take through `prepare`.
#[derive(Debug, Clone, Copy)]
enum Path {
    /// Glyph keys resolved, instances diffed (first frame or a content change).
    Full,
    /// Byte-identical to the previous frame: nothing staged at all.
    Stable,
    /// Same ids, same `Arc`, turn 0, integer offsets: uniforms only.
    Uniform,
}

#[test]
fn a_rotated_title_does_not_force_moving_axis_labels_to_rebuild() {
    if !gpu_enabled() { return; }
    let mut service=service();let mut renderer=renderer();
    let device=renderer.device().clone();let queue=renderer.queue().clone();
    let mut overlay=ResidentText::new(&device,TARGET_FORMAT,WIDTH,HEIGHT,8,512,2048,16).expect("overlay");
    let mut title=label(&mut service,1,"I",200.0,100.0,[0,0,0,255]);title.turn=1;
    for (frame,x) in [20.0,20.1,20.37,20.875].into_iter().enumerate() {
        let body=label(&mut service,0,"0123456789",x,60.0,[0,0,0,255]);
        let labels=[body,title.clone()];
        let state=overlay.prepare(&device,&queue,&mut service,&labels).expect("mixed prepare");
        if frame>0 {assert_eq!(state.instance_upload_bytes,0);assert_eq!(state.descriptor_upload_bytes,0);assert_eq!(state.mask_bytes,0);assert_eq!(state.label_upload_bytes,LABEL_UNIFORM_BYTES as u64);}
        let pixels=draw(&mut renderer,&mut overlay);
        let mut cold=ResidentText::new(&device,TARGET_FORMAT,WIDTH,HEIGHT,8,512,2048,16).expect("cold overlay");
        cold.prepare(&device,&queue,&mut service,&labels).expect("cold mixed frame");
        let expected=draw(&mut renderer,&mut cold);
        assert_eq!(compare(&expected,&pixels),(0,0),"frame={frame}");
    }
}

// ── 2. Traffic: the shortcut skips the work it claims to skip ─────────────

/// An integer move must not resolve glyph keys or touch a single instance row.
///
/// The pixel test above could in principle pass while the shortcut silently
/// fell back to the full path. This pins the traffic so a regression that
/// re-enables the expensive route shows up as numbers, not as a timing
/// difference nobody notices.
#[test]
fn an_integer_move_stages_only_the_uniform_and_never_a_glyph() {
    if !gpu_enabled() {
        eprintln!("gx-gpu-tests=off: skipping parameter-frame traffic acceptance");
        return;
    }
    let mut service = service();
    let mut renderer = renderer();
    let device = renderer.device().clone();
    let queue = renderer.queue().clone();
    let mut overlay = ResidentText::new(&device, TARGET_FORMAT, WIDTH, HEIGHT, 8, 512, 2048, 8)
        .expect("overlay");

    let first = label(&mut service, 0, "2718", 30.0, 50.0, [0, 0, 0, 255]);
    let full = overlay
        .prepare(&device, &queue, &mut service, &[first.clone()])
        .expect("first frame");
    assert!(full.upload_calls > 0, "the first frame stages masks");
    assert!(
        full.instance_upload_bytes > 0,
        "the first frame stages instance rows"
    );
    let _ = draw(&mut renderer, &mut overlay);

    let mut moved = first;
    moved.pen_x += 64.0;
    let state = overlay
        .prepare(&device, &queue, &mut service, &[moved])
        .expect("integer move");
    assert_eq!(state.instance_upload_bytes, 0, "no instance bytes move");
    assert_eq!(state.mask_bytes, 0, "no mask moves");
    assert_eq!(state.order_upload_bytes, 0, "the painter order did not change");
    assert_eq!(
        state.label_upload_bytes,
        LABEL_UNIFORM_BYTES as u64,
        "one uniform row"
    );
    assert_eq!(state.upload_calls, 1, "one write_buffer for one uniform");
}

// ── 3. Lifecycle: a new submission pins its own references ────────────────

/// Every frame must install its own pin, including one that stages no glyphs.
///
/// `Atlas::submit` takes ownership of the pending set, so a zero-upload
/// parameter frame cannot rely on its predecessor's pin. Checking the set
/// directly is the honest test: a pixel test only notices a missing pin when
/// eviction pressure is strong enough to release a glyph still in use, which
/// depends on atlas size and glyph sizes and can silently pass.
#[test]
fn a_parameter_frame_pins_its_own_glyph_references() {
    if !gpu_enabled() {
        eprintln!("gx-gpu-tests=off: skipping parameter-frame pin acceptance");
        return;
    }
    let mut service = service();
    let mut renderer = renderer();
    let device = renderer.device().clone();
    let queue = renderer.queue().clone();
    let mut overlay = ResidentText::new(&device, TARGET_FORMAT, WIDTH, HEIGHT, 8, 512, 2048, 16)
        .expect("overlay");

    let digits = "0123456789";
    let first = label(&mut service, 0, digits, 20.0, 40.0, [0, 0, 0, 255]);
    let full = overlay
        .prepare(&device, &queue, &mut service, &[first.clone()])
        .expect("first frame");
    assert!(full.upload_calls > 0, "the first frame stages masks");
    let glyphs = first.shaped.glyphs.len();
    assert_eq!(
        overlay.pending_keys(),
        glyphs * 4,
        "the first frame pins all four X variants per glyph"
    );
    let before = draw(&mut renderer, &mut overlay);

    for step in 1..=5u32 {
        // Retire the previous batch so this frame's pin is the only thing
        // protecting the glyphs (`in_flight` would otherwise mask a missing pin).
        overlay.complete_all();

        let mut moved = first.clone();
        moved.pen_x = 20.0 + f64::from(step) * 4.0;
        let state = overlay
            .prepare(&device, &queue, &mut service, &[moved.clone()])
            .expect("parameter frame");

        // The shortcut really ran: no instance row, no mask, one uniform.
        assert!(
            state.instance_uploads.is_empty() && state.glyph_rewrites == 0,
            "step {step}: expected the parameter path, got instance_uploads={:?}              glyph_rewrites={}",
            state.instance_uploads,
            state.glyph_rewrites
        );
        assert_eq!(state.mask_bytes, 0, "step {step}: no new mask");

        // ...and it installed its own pin for exactly the glyphs it draws.
        assert_eq!(
            overlay.pending_keys(),
            glyphs * 4,
            "step {step}: the parameter frame must re-pin all {glyphs} glyphs,              not inherit the previous frame's set"
        );

        let px = draw(&mut renderer, &mut overlay);
        assert!(
            ink_pixels(&px) > 20,
            "step {step}: the label vanished"
        );
        assert_ne!(px, before, "step {step}: the move really changed the image");
    }
}

#[test]
fn fractional_motion_keeps_instances_and_variants_resident() {
    if !gpu_enabled() {return;}
    let mut service=service();
    let mut renderer=renderer();
    let device=renderer.device().clone();let queue=renderer.queue().clone();
    let mut overlay=ResidentText::new(&device,TARGET_FORMAT,WIDTH,HEIGHT,8,512,2048,16).expect("overlay");
    let color=[0,0,0,255];let text="0123456789";
    // Negative coordinates exercise the asymmetric cosmic bucket thresholds.
    for (frame,x) in [20.0,20.1,20.37,20.125,20.375,20.625,20.875,-0.125,-0.375,-0.625,-0.875,20.0].into_iter().enumerate() {
        let request=label(&mut service,0,text,x,60.0,color);
        let state=overlay.prepare(&device,&queue,&mut service,&[request]).expect("prepare");
        if frame>0 {
            assert_eq!(state.glyph_rewrites,0);
            assert_eq!(state.instance_upload_bytes,0);
            assert_eq!(state.descriptor_upload_bytes,0);
            assert_eq!(state.mask_bytes,0);
            assert_eq!(overlay.pending_keys(),40);
        }
        let pixels=draw(&mut renderer,&mut overlay);
        let expected=if x>=0.0 {render_t3(&mut service,text,x,60.0,color)} else {
            // T3's public text-area API refuses negative origins. Its CPU
            // placement rule remains the reference via the exact fallback.
            let mut cpu=ResidentText::new(&device,TARGET_FORMAT,WIDTH,HEIGHT,8,512,2048,16).expect("CPU fallback");
            let mut reference=label(&mut service,0,text,x,60.0,color);
            let mut layout=(*reference.shaped).clone();layout.glyphs[0].x=1e-10;reference.shaped=Arc::new(layout);
            cpu.prepare(&device,&queue,&mut service,&[reference]).expect("CPU placement");
            draw(&mut renderer,&mut cpu)
        };
        assert_eq!(compare(&expected,&pixels),(0,0),"frame={frame} x={x}");
    }
}

// ── 4. Lifecycle: abort forces a full re-send ─────────────────────────────

/// After an aborted frame the next frame must re-send everything it needs.
///
/// The full path already has this contract; the parameter path must not inherit
/// a "the device already has this" belief from a frame whose bytes never
/// reached an encoder.
#[test]
fn an_aborted_parameter_frame_is_fully_resent() {
    if !gpu_enabled() {
        eprintln!("gx-gpu-tests=off: skipping abort recovery acceptance");
        return;
    }
    let mut service = service();
    let mut renderer = renderer();
    let device = renderer.device().clone();
    let queue = renderer.queue().clone();
    let mut overlay = ResidentText::new(&device, TARGET_FORMAT, WIDTH, HEIGHT, 8, 512, 2048, 8)
        .expect("overlay");

    let first = label(&mut service, 0, "4096", 30.0, 45.0, [0, 0, 0, 255]);
    overlay
        .prepare(&device, &queue, &mut service, &[first.clone()])
        .expect("first frame");
    let good = draw(&mut renderer, &mut overlay);
    assert!(ink_pixels(&good) > 20, "the first frame draws");

    // Prepare a parameter frame, then abandon it without flushing.
    let mut moved = first.clone();
    moved.pen_x = 90.0;
    let abandoned = overlay
        .prepare(&device, &queue, &mut service, &[moved.clone()])
        .expect("parameter frame");
    assert!(
        !abandoned.label_uploads.is_empty(),
        "the abandoned frame had work pending"
    );
    overlay.abort_uploads();

    // The same logical frame again: it must stage the uniform once more,
    // because the abandoned bytes never reached the device.
    let retried = overlay
        .prepare(&device, &queue, &mut service, &[moved])
        .expect("retry after abort");
    assert!(
        !retried.label_uploads.is_empty(),
        "after an abort the uniform must be staged again, not assumed published"
    );
    let after = draw(&mut renderer, &mut overlay);
    assert!(ink_pixels(&after) > 20, "the retried frame draws");

    let reference = render_t3(&mut service, "4096", 90.0, 45.0, [0, 0, 0, 255]);
    let (differing, worst) = compare(&reference, &after);
    assert_eq!(
        differing, 0,
        "the recovered frame must equal T3, not merely draw ink: {differing} pixels differ, \
         worst channel {worst}"
    );
}

// ── 5. Mixing: parameter frames interleaved with real changes ────────────

/// Parameter frames interleaved with content changes and fractional moves must
/// each take the correct route and still match T3.
///
/// A shortcut that misjudges one input is the dangerous failure: it would keep
/// drawing the old glyphs while claiming success. This walks an explicit script
/// instead of a `step % 4` cycle. Fractional origins retain the parameter route;
/// changing content must still enter layout resolution.
#[test]
fn mixed_frames_choose_the_right_path_and_still_match_t3() {
    if !gpu_enabled() {
        eprintln!("gx-gpu-tests=off: skipping mixed-frame acceptance");
        return;
    }
    let mut service = service();
    let mut renderer = renderer();
    let device = renderer.device().clone();
    let queue = renderer.queue().clone();
    let mut overlay = ResidentText::new(&device, TARGET_FORMAT, WIDTH, HEIGHT, 8, 512, 2048, 8)
        .expect("overlay");

    let mut current = label(&mut service, 0, "1234", 30.0, 50.0, [0, 0, 0, 255]);

    // (apply the input, expected route, what the input means)
    let script: [(&str, fn(&mut OverlayLabel, &mut TextService), Path); 8] = [
        ("first appearance", |_, _| {}, Path::Full),
        ("repeat, nothing changed", |_, _| {}, Path::Stable),
        ("integer move +9", |l, _| l.pen_x += 9.0, Path::Uniform),
        ("integer move +9 y", |l, _| l.baseline_y += 9.0, Path::Uniform),
        ("fractional move +0.25", |l, _| l.pen_x += 0.25, Path::Uniform),
        ("integer move +9 (origin still fractional)", |l, _| l.pen_x += 9.0, Path::Uniform),
        (
            "content change to 5678",
            |l, service| {
                l.shaped = service.measure("5678", style()).expect("measure").shaped;
            },
            Path::Full,
        ),
        ("recolour at the same place", |l, _| l.color = [10, 90, 200, 255], Path::Uniform),
    ];

    for (index, (name, apply, expect)) in script.iter().enumerate() {
        if index > 0 {
            apply(&mut current, &mut service);
        }
        let state = overlay
            .prepare(&device, &queue, &mut service, &[current.clone()])
            .unwrap_or_else(|error| panic!("step {index} ({name}) must prepare: {error:?}"));

        match expect {
            Path::Full => assert!(
                state.upload_calls > 0,
                "step {index} ({name}): the full path must stage real work"
            ),
            Path::Stable => assert_eq!(
                state.upload_calls, 0,
                "step {index} ({name}): an unchanged frame stages nothing"
            ),
            Path::Uniform => assert!(
                state.instance_uploads.is_empty(),
                "step {index} ({name}): a parameter frame rewrites no instance row                  (instance_uploads={:?}, glyph_rewrites={}, masks={} B)",
                state.instance_uploads, state.glyph_rewrites, state.mask_bytes
            ),
        }

        let resident = draw(&mut renderer, &mut overlay);
        let reference = render_t3(
            &mut service,
            &current.shaped.text.to_string(),
            current.pen_x,
            current.baseline_y,
            current.color,
        );
        let (differing, worst) = compare(&reference, &resident);
        assert_eq!(
            differing, 0,
            "step {index} ({name}): {differing} pixels differ from T3, worst channel {worst};              pen_x={} baseline_y={} color={:?}",
            current.pen_x, current.baseline_y, current.color
        );
    }
}
