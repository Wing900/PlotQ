//! Acceptance for `tmp/gx-t4-t6/root-performance-fix-02.md`.
//!
//! Batch two added three things that each need their own proof, because all
//! three are *reuse*: they keep work from a previous frame and assume it is
//! still valid. A reuse bug is silent — the frame draws something, just the
//! wrong something — so every case here compares against the T3 reference,
//! which is a different renderer and cannot share a bug.
//!
//! * **Order reuse** — an equal-length content change must stage `0 B` of order.
//!   A length change or a moved chunk must restage it.
//! * **Scratch reuse** — a frame reused from the previous frame's buffers must
//!   still produce the same bytes as one built from scratch.
//! * **Atlas growth recovery** — a page that grows and moves every resident
//!   slot must reload every mask, and a frame abandoned mid-growth must leave
//!   the next frame able to recover.

#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::sync::Arc;

use matplotlib_gx_core::render::primitives::text::resident::{
    LABEL_UNIFORM_BYTES, OverlayLabel, ResidentText,
};
use matplotlib_gx_core::render::primitives::text::{
    GlyphonPlacement, TextBatchRequest, TextLabelId, TextLabelSpec,
};
use matplotlib_gx_core::render::{Antialiasing, OffscreenRenderer, RendererConfig, TARGET_FORMAT};
use matplotlib_gx_core::text::{TextLimits, TextService, TextStyle, TextWrap};

#[path = "../fixtures/gx-t1-text/manifest.rs"]
mod manifest;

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

/// Render one label through T3 (glyphon + `CustomGlyph`).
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
    let mut encoder = renderer
        .device()
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("t3 batch-two reference"),
        });
    {
        let _clear = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("t3 batch-two clear"),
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

/// Draw the prepared resident frame, using the product's own lifecycle.
fn draw(renderer: &mut OffscreenRenderer, overlay: &mut ResidentText) -> Vec<u8> {
    let device = renderer.device().clone();
    let queue = renderer.queue().clone();
    let bindings = overlay.bindings(&device, &queue);
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("resident batch-two draw"),
    });
    {
        let _clear = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("resident batch-two clear"),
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
    let outcome = overlay.flush_uploads(&mut encoder);
    renderer.encode_resident_text_into(overlay, &bindings, &mut encoder);
    queue.submit([encoder.finish()]);
    overlay.note_submitted();
    overlay.commit_uploads();
    overlay.after_submit(&queue);
    let _ = outcome;
    renderer.readback().expect("readback").rgba
}

fn compare(reference: &[u8], candidate: &[u8]) -> (usize, u8) {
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

fn ink_pixels(rgba: &[u8]) -> usize {
    rgba.chunks_exact(4)
        .filter(|px| px[0] < 200 || px[1] < 200 || px[2] < 200)
        .count()
}

// ── 1. Order table reuse ─────────────────────────────────────────────────

/// An equal-length content change must not restage the draw-order table.
///
/// Batch two keeps the order whenever slots, order, chunk addresses and glyph
/// counts are unchanged. Content of the same length satisfies all four, so the
/// order bytes must be zero — and the image must still be right, because
/// keeping the table is only safe if the new glyphs land in the same rows.
#[test]
fn an_equal_length_content_change_keeps_the_order_table() {
    if !gpu_enabled() {
        eprintln!("gx-gpu-tests=off: skipping order reuse acceptance");
        return;
    }
    let mut service = service();
    let mut renderer = renderer();
    let device = renderer.device().clone();
    let queue = renderer.queue().clone();
    let mut overlay = ResidentText::new(&device, TARGET_FORMAT, WIDTH, HEIGHT, 8, 512, 2048, 16)
        .expect("overlay");

    let first = label(&mut service, 0, "1234", 40.0, 60.0, [0, 0, 0, 255]);
    let state = overlay
        .prepare(&device, &queue, &mut service, &[first.clone()])
        .expect("first frame");
    assert!(state.upload_calls > 0, "the first frame stages work");
    let _ = draw(&mut renderer, &mut overlay);

    // Same slot, same length, different digits: every axis the order depends on
    // is unchanged.
    let mut changed = first.clone();
    changed.shaped = service.measure("5678", style()).expect("measure").shaped;
    let state = overlay
        .prepare(&device, &queue, &mut service, &[changed.clone()])
        .expect("equal-length change");

    assert_eq!(
        state.order_upload_bytes, 0,
        "an equal-length content change must keep the order table (order_changed={})",
        state.order_changed
    );
    assert!(
        state.instance_upload_bytes > 0,
        "the glyph rows themselves must be rewritten: different digits, different masks"
    );

    let resident = draw(&mut renderer, &mut overlay);
    let reference = render_t3(&mut service, "5678", 40.0, 60.0, [0, 0, 0, 255]);
    let (differing, worst) = compare(&reference, &resident);
    assert_eq!(
        differing, 0,
        "{differing} pixels differ from T3 after an equal-length change, worst channel {worst}"
    );
}

/// A length change must restage the order table.
///
/// The order rows carry each label's chunk start and glyph count, so a label
/// that grows or shrinks invalidates them. If the reuse condition missed this,
/// the tail glyphs would be drawn with a stale count.
#[test]
fn a_length_change_restages_the_order_table() {
    if !gpu_enabled() {
        eprintln!("gx-gpu-tests=off: skipping order invalidation acceptance");
        return;
    }
    let mut service = service();
    let mut renderer = renderer();
    let device = renderer.device().clone();
    let queue = renderer.queue().clone();
    let mut overlay = ResidentText::new(&device, TARGET_FORMAT, WIDTH, HEIGHT, 8, 512, 2048, 16)
        .expect("overlay");

    let short = label(&mut service, 0, "1234", 40.0, 60.0, [0, 0, 0, 255]);
    overlay
        .prepare(&device, &queue, &mut service, &[short.clone()])
        .expect("short frame");
    let _ = draw(&mut renderer, &mut overlay);

    // Grow the label: more glyphs, so the order row must change.
    let mut longer = short.clone();
    longer.shaped = service.measure("1234567", style()).expect("measure").shaped;
    let state = overlay
        .prepare(&device, &queue, &mut service, &[longer.clone()])
        .expect("grown label");
    assert!(
        state.order_changed || state.order_upload_bytes > 0,
        "a longer label changes its glyph count, so the order table must be restaged"
    );
    let resident = draw(&mut renderer, &mut overlay);
    let reference = render_t3(&mut service, "1234567", 40.0, 60.0, [0, 0, 0, 255]);
    let (differing, worst) = compare(&reference, &resident);
    assert_eq!(
        differing, 0,
        "grown label: {differing} pixels differ from T3, worst channel {worst}"
    );

    // And shrink back: the tail must be blanked, not left over.
    let mut shorter = longer.clone();
    shorter.shaped = service.measure("123", style()).expect("measure").shaped;
    let state = overlay
        .prepare(&device, &queue, &mut service, &[shorter])
        .expect("shrunk label");
    assert!(
        state.order_changed || state.order_upload_bytes > 0,
        "a shorter label changes its glyph count, so the order table must be restaged"
    );
    let resident = draw(&mut renderer, &mut overlay);
    let reference = render_t3(&mut service, "123", 40.0, 60.0, [0, 0, 0, 255]);
    let (differing, worst) = compare(&reference, &resident);
    assert_eq!(
        differing, 0,
        "shrunk label: {differing} pixels differ from T3, worst channel {worst} \
         (a leftover tail would show here)"
    );
}

// ── 2. Scratch reuse produces identical bytes ────────────────────────────

/// A frame built with reused buffers must match a frame built from scratch.
///
/// Batch two reuses the glyph, request and instance buffers across frames. A
/// buffer that was not fully cleared would leak the previous frame's tail into
/// this one, which shows up as extra or stale glyphs.
#[test]
fn a_reused_frame_matches_a_freshly_built_one() {
    if !gpu_enabled() {
        eprintln!("gx-gpu-tests=off: skipping scratch reuse acceptance");
        return;
    }
    let mut service = service();

    // Build the same target frame twice: once through a long-lived overlay that
    // has already drawn bigger and smaller frames, once on a fresh overlay.
    let mut reused_renderer = renderer();
    let reused_device = reused_renderer.device().clone();
    let reused_queue = reused_renderer.queue().clone();
    let mut reused = ResidentText::new(
        &reused_device,
        TARGET_FORMAT,
        WIDTH,
        HEIGHT,
        8,
        512,
        2048,
        16,
    )
    .expect("overlay");

    // Warm the buffers with a larger frame, then a smaller one.
    let big: Vec<OverlayLabel> = (0..4)
        .map(|i| {
            label(
                &mut service,
                i,
                "12345678",
                20.0 + f64::from(i) * 50.0,
                40.0,
                [0, 0, 0, 255],
            )
        })
        .collect();
    reused
        .prepare(&reused_device, &reused_queue, &mut service, &big)
        .expect("warm-up frame");
    let _ = draw(&mut reused_renderer, &mut reused);

    let small = vec![label(&mut service, 0, "42", 30.0, 50.0, [0, 0, 0, 255])];
    reused
        .prepare(&reused_device, &reused_queue, &mut service, &small)
        .expect("small frame");
    let _ = draw(&mut reused_renderer, &mut reused);

    // The frame under test.
    let target = vec![
        label(&mut service, 0, "314", 40.0, 60.0, [0, 0, 0, 255]),
        label(&mut service, 1, "271", 140.0, 60.0, [0, 0, 0, 255]),
    ];
    reused
        .prepare(&reused_device, &reused_queue, &mut service, &target)
        .expect("target frame on the reused overlay");
    let reused_px = draw(&mut reused_renderer, &mut reused);

    // A fresh overlay drawing the same frame.
    let mut fresh_renderer = renderer();
    let fresh_device = fresh_renderer.device().clone();
    let fresh_queue = fresh_renderer.queue().clone();
    let mut fresh = ResidentText::new(
        &fresh_device,
        TARGET_FORMAT,
        WIDTH,
        HEIGHT,
        8,
        512,
        2048,
        16,
    )
    .expect("overlay");
    fresh
        .prepare(&fresh_device, &fresh_queue, &mut service, &target)
        .expect("target frame on a fresh overlay");
    let fresh_px = draw(&mut fresh_renderer, &mut fresh);

    let (differing, worst) = compare(&fresh_px, &reused_px);
    assert_eq!(
        differing, 0,
        "a reused frame must equal a freshly built one: {differing} pixels differ, \
         worst channel {worst}"
    );
    assert!(ink_pixels(&reused_px) > 20, "the frame really drew");
}

// ── 3. Atlas growth: every mask reloaded, abandoned growth recovers ──────

/// Growing the atlas must reload every resident mask at its new address.
///
/// The page moves, so every UV changes. A mask that is not re-uploaded samples
/// whatever the new texture happens to hold — the classic "blank or scrambled
/// glyph" failure.
#[test]
fn growing_the_atlas_reloads_every_resident_mask() {
    if !gpu_enabled() {
        eprintln!("gx-gpu-tests=off: skipping atlas growth acceptance");
        return;
    }
    let mut service = service();
    let mut renderer = renderer();
    let device = renderer.device().clone();
    let queue = renderer.queue().clone();
    // Start tiny and allow growth: the first frame must force a resize.
    let mut overlay = ResidentText::new(&device, TARGET_FORMAT, WIDTH, HEIGHT, 8, 64, 1024, 16)
        .expect("overlay");

    let mut expected: Vec<(String, f64, f64, [u8; 4])> = Vec::new();
    let mut prepared: Vec<OverlayLabel> = Vec::new();
    for i in 0..6u32 {
        let text = format!("{}", 1000 + i);
        let pen_x = 20.0 + f64::from(i % 3) * 60.0;
        let baseline_y = 40.0 + f64::from(i / 3) * 40.0;
        prepared.push(label(&mut service, i, &text, pen_x, baseline_y, [0, 0, 0, 255]));
        expected.push((text, pen_x, baseline_y, [0, 0, 0, 255]));
    }

    let state = overlay
        .prepare(&device, &queue, &mut service, &prepared)
        .expect("frame that grows the atlas");
    assert!(
        state.upload_calls > 0,
        "the growing frame must stage masks"
    );
    let grown_px = draw(&mut renderer, &mut overlay);
    assert!(ink_pixels(&grown_px) > 20, "the grown frame draws ink");

    // Every label must still be correct after the move.
    for (i, (text, pen_x, baseline_y, color)) in expected.iter().enumerate() {
        let single = render_t3(&mut service, text, *pen_x, *baseline_y, *color);
        // The resident frame holds all six labels, so only compare each label's
        // own band: a missing mask would leave that band blank.
        let band_top = ((HEIGHT as f64 - baseline_y - 16.0).max(0.0)) as u32;
        let band_bottom = ((HEIGHT as f64 - baseline_y + 16.0).min(f64::from(HEIGHT))) as u32;
        let left = (pen_x - 8.0).max(0.0) as u32;
        let right = ((pen_x + 50.0) as u32).min(WIDTH);
        let mut differing = 0;
        for y in band_top..band_bottom {
            for x in left..right {
                let at = ((y * WIDTH + x) * 4) as usize;
                if single[at..at + 4] != grown_px[at..at + 4] {
                    differing += 1;
                }
            }
        }
        assert_eq!(
            differing, 0,
            "label {i} ({text:?}) at ({pen_x}, {baseline_y}): {differing} pixels differ after \
             the atlas grew, so its mask was not reloaded at the new address"
        );
    }
}

/// A frame abandoned mid-growth must leave the next frame able to recover.
///
/// Batch two marks the device state invalid and tracks uncommitted keys so an
/// abandoned growth cannot leave a resident record pointing at a mask that was
/// never uploaded.
#[test]
fn an_abandoned_growth_still_recovers_on_the_next_frame() {
    if !gpu_enabled() {
        eprintln!("gx-gpu-tests=off: skipping abandoned growth acceptance");
        return;
    }
    let mut service = service();
    let mut renderer = renderer();
    let device = renderer.device().clone();
    let queue = renderer.queue().clone();
    let mut overlay = ResidentText::new(&device, TARGET_FORMAT, WIDTH, HEIGHT, 8, 64, 1024, 16)
        .expect("overlay");

    // One label, then abandon the frame before it reaches an encoder.
    let first = label(&mut service, 0, "1234", 40.0, 60.0, [0, 0, 0, 255]);
    overlay
        .prepare(&device, &queue, &mut service, &[first.clone()])
        .expect("first frame");
    overlay.abort_uploads();

    // Force a growth in an abandoned frame: more glyphs than the small page holds.
    let mut many: Vec<OverlayLabel> = Vec::new();
    for i in 0..6u32 {
        many.push(label(
            &mut service,
            i,
            &format!("{}", 2000 + i),
            20.0 + f64::from(i % 3) * 60.0,
            40.0 + f64::from(i / 3) * 40.0,
            [0, 0, 0, 255],
        ));
    }
    let _ = overlay.prepare(&device, &queue, &mut service, &many);
    overlay.abort_uploads();

    // The next frame must recover: stage everything it needs and draw correctly.
    let state = overlay
        .prepare(&device, &queue, &mut service, &many)
        .expect("recovery frame");
    assert!(
        state.upload_calls > 0 || state.mask_bytes > 0,
        "the recovery frame must restage what the abandoned frame never sent"
    );
    let px = draw(&mut renderer, &mut overlay);
    assert!(
        ink_pixels(&px) > 20,
        "the recovery frame drew no ink, so the abandoned growth left the overlay broken"
    );

    // Every label must be correct, not merely present.
    for (i, label_ref) in many.iter().enumerate() {
        let text = label_ref.shaped.text.to_string();
        let single = render_t3(
            &mut service,
            &text,
            label_ref.pen_x,
            label_ref.baseline_y,
            label_ref.color,
        );
        let baseline_y = label_ref.baseline_y;
        let pen_x = label_ref.pen_x;
        let band_top = ((HEIGHT as f64 - baseline_y - 16.0).max(0.0)) as u32;
        let band_bottom = ((HEIGHT as f64 - baseline_y + 16.0).min(f64::from(HEIGHT))) as u32;
        let left = (pen_x - 8.0).max(0.0) as u32;
        let right = ((pen_x + 50.0) as u32).min(WIDTH);
        let mut differing = 0;
        for y in band_top..band_bottom {
            for x in left..right {
                let at = ((y * WIDTH + x) * 4) as usize;
                if single[at..at + 4] != px[at..at + 4] {
                    differing += 1;
                }
            }
        }
        assert_eq!(
            differing, 0,
            "label {i} ({text:?}) after recovery: {differing} pixels differ, so a stale UV or \
             a missing mask survived the abandoned growth"
        );
    }
}

// ── 4. Slot reuse after deletion ────────────────────────────────────────

/// Deleting a label and reusing its slot must not inherit the old glyphs.
#[test]
fn a_reused_slot_does_not_inherit_the_old_glyphs() {
    if !gpu_enabled() {
        eprintln!("gx-gpu-tests=off: skipping slot reuse acceptance");
        return;
    }
    let mut service = service();
    let mut renderer = renderer();
    let device = renderer.device().clone();
    let queue = renderer.queue().clone();
    let mut overlay = ResidentText::new(&device, TARGET_FORMAT, WIDTH, HEIGHT, 8, 512, 2048, 16)
        .expect("overlay");

    let a = label(&mut service, 0, "1234", 40.0, 60.0, [0, 0, 0, 255]);
    let b = label(&mut service, 1, "5678", 140.0, 60.0, [0, 0, 0, 255]);
    overlay
        .prepare(&device, &queue, &mut service, &[a.clone(), b.clone()])
        .expect("two labels");
    let _ = draw(&mut renderer, &mut overlay);

    // Delete slot 0: only slot 1 remains.
    overlay
        .prepare(&device, &queue, &mut service, &[b.clone()])
        .expect("delete slot 0");
    let _ = draw(&mut renderer, &mut overlay);

    // Reuse slot 0 with different, longer content.
    let recycled = label(&mut service, 0, "999999", 40.0, 60.0, [0, 0, 0, 255]);
    let state = overlay
        .prepare(&device, &queue, &mut service, &[recycled.clone(), b])
        .expect("reuse slot 0");
    assert!(
        state.upload_calls > 0 || state.mask_bytes > 0,
        "the recycled slot needs its own masks"
    );
    let px = draw(&mut renderer, &mut overlay);

    let single = render_t3(&mut service, "999999", 40.0, 60.0, [0, 0, 0, 255]);
    let mut differing = 0;
    for y in 20..100u32 {
        for x in 30..120u32 {
            let at = ((y * WIDTH + x) * 4) as usize;
            if single[at..at + 4] != px[at..at + 4] {
                differing += 1;
            }
        }
    }
    assert_eq!(
        differing, 0,
        "the reused slot shows {differing} pixels that differ from its own text, \
         so it inherited the deleted label's glyphs"
    );
}

/// Silence the unused constant warning when the file is compiled without the
/// uniform-byte assertion below being reached.
const _: u64 = LABEL_UNIFORM_BYTES as u64;
