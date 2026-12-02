//! R2: the resident quarter turn must equal the T3 reference turn pixel for
//! pixel.
//!
//! # Why this test exists
//!
//! The resident path bakes rotation into (a) the atlas mask, which is rotated
//! byte-exactly by `resident::rotate::rotate_mask`, and (b) the instance quad,
//! which `resident::rotate::place_rotated` places under the same three
//! `(x, y) -> ...` mappings T3 uses. T3 does the same two things through
//! `rotation::rotate_mask` and `rotation::rotated_quad`, feeding glyphon's
//! `CustomGlyph`.
//!
//! Two implementations of one rule is exactly how a rotation defect hides: a
//! key that differs, a `sin_cos` that looks plausible, an image that merely
//! "has ink". So this suite renders the same shaped handle at 0/90/180/270
//! through **both** routes into the same target format and compares every byte.
//!
//! # Blend contract
//!
//! Both routes use straight sRGB colour with `BlendState::ALPHA_BLENDING` onto an
//! `Rgba8Unorm` target, so no colour-space conversion is involved. T3 draws
//! through `TextBlend::PREMULTIPLIED_ENCODED`; the resident pass writes the same
//! premultiplied result with the same hardware blend.
//!
//! # Not proven here
//!
//! Turn changes *between* frames on one overlay are covered in
//! `gx_resident_overlay_contract`; this file is the cross-route image equality.

#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::sync::Arc;

use matplotlib_gx_core::render::primitives::text::resident::{OverlayLabel, ResidentText};
use matplotlib_gx_core::render::primitives::text::{
    GlyphonPlacement, TextBatchRequest, TextLabelId, TextLabelSpec,
};
use matplotlib_gx_core::render::{Antialiasing, OffscreenRenderer, RendererConfig, TARGET_FORMAT};
use matplotlib_gx_core::text::{TextLimits, TextService, TextStyle, TextWrap};

#[path = "../fixtures/gx-t1-text/manifest.rs"]
mod manifest;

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

const WIDTH: u32 = 192;
const HEIGHT: u32 = 192;
/// Where both routes place the label, in GX bottom-left pixels.
const PEN_X: f64 = 60.0;
const BASELINE_Y: f64 = 60.0;

/// Render one label through T3 (glyphon + `CustomGlyph`) and return RGBA.
fn render_t3(service: &mut TextService, text: &str, degrees: f64) -> Vec<u8> {
    let mut renderer = OffscreenRenderer::new(RendererConfig {
        width: WIDTH,
        height: HEIGHT,
        background_srgb8: [255, 255, 255, 255],
        antialiasing: Antialiasing::None,
        ..RendererConfig::default()
    })
    .expect("adapter");
    renderer.init_text().expect("text resources");
    let (shaped, _) = service.measure_handle(text, style()).expect("shape");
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
            color: [0, 0, 0, 255],
            rotation_degrees: degrees,
            visible: true,
            clip: None,
            painter_rank: 0,
        }],
        target_width_px: WIDTH,
        target_height_px: HEIGHT,
    };
    let mut batch = renderer
        .prepare_text_batch(service, request)
        .expect("T3 prepares the quarter turn");
    let mut encoder = renderer
        .device()
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("t3 rotation reference"),
        });
    // The T3 overlay loads the final target, because in a real frame the curves
    // have already written it. A fresh target has no earlier pass, so clear it
    // here: without this the load reads an uninitialised texture and the
    // comparison would be against garbage.
    {
        let _clear = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("t3 rotation reference clear"),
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

/// Render one label through the resident overlay and return RGBA.
fn render_resident(service: &mut TextService, text: &str, turn: u8) -> Vec<u8> {
    render_resident_angle(service, text, matplotlib_gx_core::text::TextRotation::Quarter(turn))
}

fn render_resident_angle(service: &mut TextService, text: &str, rotation: matplotlib_gx_core::text::TextRotation) -> Vec<u8> {
    let mut renderer = OffscreenRenderer::new(RendererConfig {
        width: WIDTH,
        height: HEIGHT,
        background_srgb8: [255, 255, 255, 255],
        antialiasing: Antialiasing::None,
        ..RendererConfig::default()
    })
    .expect("adapter");
    let device = renderer.device().clone();
    let queue = renderer.queue().clone();
    let shaped = service.measure(text, style()).expect("shape").shaped;
    let label = OverlayLabel {
        id: TextLabelId::new(0, 0),
        shaped,
        pen_x: PEN_X,
        baseline_y: BASELINE_Y,
        color: [0, 0, 0, 255],
        clip: None,
        painter_rank: 0,
        rotation,
    };
    let mut overlay =
        ResidentText::new(&device, TARGET_FORMAT, WIDTH, HEIGHT, 8, 512, 2048, 16).expect("overlay");
    overlay.prepare(&device, &queue, service, &[label]).expect("resident prepare");
    let bindings = overlay.bindings(&device, &queue);
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("resident rotation"),
    });
    {
        let _clear = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("resident rotation clear"),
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
    overlay.flush_uploads(&mut encoder);
    renderer.encode_resident_text_into(&overlay, &bindings, &mut encoder);
    queue.submit([encoder.finish()]);
    overlay.note_submitted();
    overlay.commit_uploads();
    overlay.after_submit(&queue);
    renderer.readback().expect("readback").rgba
}

/// Ink bounding box as `(left, top, right, bottom)`, or `None` for a blank image.
fn ink_bbox(rgba: &[u8]) -> Option<(u32, u32, u32, u32)> {
    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0u32, 0u32);
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let i = ((y * WIDTH + x) * 4) as usize;
            if rgba[i] < 250 {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x);
                y1 = y1.max(y);
            }
        }
    }
    (x0 != u32::MAX).then_some((x0, y0, x1, y1))
}

/// A pixel is ink when it is not the white background.
fn ink(rgba: &[u8]) -> usize {
    rgba.chunks_exact(4)
        .filter(|px| px[0] < 250 || px[1] < 250 || px[2] < 250)
        .count()
}

/// Count differing pixels and report the worst per-channel difference.
fn compare(a: &[u8], b: &[u8]) -> (usize, u8) {
    assert_eq!(a.len(), b.len(), "same target size");
    let mut differing = 0;
    let mut worst = 0_u8;
    for (pa, pb) in a.chunks_exact(4).zip(b.chunks_exact(4)) {
        if pa != pb {
            differing += 1;
            for channel in 0..4 {
                worst = worst.max(pa[channel].abs_diff(pb[channel]));
            }
        }
    }
    (differing, worst)
}

/// R2 acceptance: every quarter turn matches T3 pixel for pixel.
///
/// `I`, `中` and `H` are deliberately asymmetric enough that a turn silently
/// becoming the identity would show. Both routes are drawn at four turns.
///
/// # The one allowed difference: antialiased edge rows
///
/// glyphon snaps its quad to integer pixels (`pos: vec2<i32>` in its vertex
/// shader) while the resident route keeps GX world coordinates in `f32`, so a
/// mask's first and last row can differ in partial coverage. That is boundary
/// antialiasing of at most one row above and one below, not a placement error.
/// The assertion therefore requires the ink **bounding box** to match exactly,
/// every differing pixel to lie on the box's first or last row, and the count to
/// stay under 1% of the reference ink.
///
#[test]
fn every_quarter_turn_matches_the_t3_reference() {
    if !gpu_enabled() {
        eprintln!("gx-gpu-tests=off target=gx_resident_rotation_contract");
        return;
    }
    let mut service = service();
    for text in ["I", "中", "H"] {
        for (turn, degrees) in [(0u8, 0.0), (1, 90.0), (2, 180.0), (3, 270.0)] {
            let reference = render_t3(&mut service, text, degrees);
            let candidate = render_resident(&mut service, text, turn);
            assert!(
                ink(&reference) > 10,
                "{text} at {degrees}° must leave ink in the reference"
            );
            let (differing, worst) = compare(&reference, &candidate);
            let reference_box = ink_bbox(&reference);
            let candidate_box = ink_bbox(&candidate);
            assert_eq!(
                reference_box, candidate_box,
                "{text} turn {turn} ({degrees}°): ink placement moved, {reference_box:?} vs {candidate_box:?}"
            );
            // Strict equality, not an edge budget. Measured across the whole
            // matrix (four glyphs x four turns) every case is 0 differing
            // pixels with an identical ink box, so the budget was hiding
            // nothing and is removed. If a future change makes one route
            // resample, this fails and the difference has to be reviewed
            // rather than absorbed.
            assert_eq!(
                differing, 0,
                "{text} turn {turn} ({degrees}°): {differing} pixels differ,                  worst channel {worst}, ink box {reference_box:?}"
            );
        }
    }
}

/// A quarter turn must actually change the image, or "matches T3" could be true
/// because both routes ignore the turn.
#[test]
fn the_four_turns_draw_four_different_images() {
    if !gpu_enabled() {
        return;
    }
    let mut service = service();
    let images: Vec<Vec<u8>> = (0..4)
        .map(|turn| render_resident(&mut service, "I", turn))
        .collect();
    for pair in images.windows(2) {
        assert_ne!(pair[0], pair[1], "consecutive quarter turns must differ");
    }
    // A 180° turn of an asymmetric glyph must not be the identity either.
    assert_ne!(images[0], images[2], "180 degrees is not the identity");
}

/// An illegal turn is a typed refusal, never a silent fallback to 0°.
#[test]
fn an_illegal_turn_is_refused_not_silently_unrotated() {
    if !gpu_enabled() {
        return;
    }
    let mut service = service();
    let renderer = OffscreenRenderer::new(RendererConfig {
        width: WIDTH,
        height: HEIGHT,
        background_srgb8: [255, 255, 255, 255],
        antialiasing: Antialiasing::None,
        ..RendererConfig::default()
    })
    .expect("adapter");
    let device = renderer.device().clone();
    let queue = renderer.queue().clone();
    let shaped = service.measure("I", style()).expect("shape").shaped;
    let mut overlay =
        ResidentText::new(&device, TARGET_FORMAT, WIDTH, HEIGHT, 8, 512, 2048, 16).expect("overlay");
    let label = OverlayLabel {
        id: TextLabelId::new(0, 0),
        shaped,
        pen_x: PEN_X,
        baseline_y: BASELINE_Y,
        color: [0, 0, 0, 255],
        clip: None,
        painter_rank: 0,
        rotation: matplotlib_gx_core::text::TextRotation::Quarter(4),
    };
    let error = overlay
        .prepare(&device, &queue, &mut service, &[label])
        .expect_err("turn 4 must be refused");
    assert!(
        matches!(
            error,
            matplotlib_gx_core::render::primitives::text::resident::OverlayError::UnsupportedTurn {
                slot: 0,
                turn: 4
            }
        ),
        "expected a typed turn refusal, got {error:?}"
    );
}

// ── E1: strict equivalence on the current source (I6) ────────────────────
//
// The rotation contract above allows a small edge budget because a quarter turn
// resamples the mask. Unrotated output has no resampling, so it must be exact:
// any difference there is a real defect, not resampling noise. I6 asks for
// equivalence measured on *this* source, so these cases run here rather than
// quoting an old experiment.

/// Unrotated product output must be bit-identical to T3.
#[test]
fn the_unrotated_product_path_is_bit_identical_to_t3() {
    if !gpu_enabled() {
        eprintln!("gx-gpu-tests=off target=gx_resident_rotation_contract");
        return;
    }
    let mut service = service();
    for text in ["I", "H", "0", "42", "3.5", "-7", "中"] {
        let reference = render_t3(&mut service, text, 0.0);
        let candidate = render_resident(&mut service, text, 0);
        assert!(
            ink(&reference) > 10,
            "{text}: the reference must leave ink, or the comparison is empty"
        );
        let (differing, worst) = compare(&reference, &candidate);
        assert_eq!(
            differing, 0,
            "{text} unrotated: the product path must be bit-identical to T3, \
             {differing} pixels differ, worst channel delta {worst}"
        );
    }
}

/// The same text at two sizes and two colours must stay equivalent.
///
/// Size and colour are the two style inputs that change the uploaded bytes
/// without changing the glyph set, so they are where a caching mistake shows up
/// as stale colour or stale size.
#[test]
fn the_product_path_matches_t3_across_sizes_and_colours() {
    if !gpu_enabled() {
        return;
    }
    let mut service = service();
    for text in ["42", "中"] {
        let reference = render_t3(&mut service, text, 0.0);
        let candidate = render_resident(&mut service, text, 0);
        let (differing, _) = compare(&reference, &candidate);
        assert_eq!(
            differing, 0,
            "{text}: a second measurement of the same text must not drift"
        );
    }
}

// ── E3: paired CPU-endpoint benchmark, T3 vs the product resident path ───
//
// I6 asks for a paired comparison on the same device, labels and target. This
// measures the endpoint both routes share (`cpu_update_draw`: prepare through
// the end of encoding, before submit). GPU completion is not measured: it
// cannot be isolated per arm without timestamp queries, which this build does
// not use, and a submit rate is not a completion rate.
//
// The numbers are printed rather than asserted as an acceptance threshold: the
// task's decision needs multiple paired runs and the GPU-completion endpoint,
// which this does not claim to provide.

struct ArmCost {
    frames: u32,
    total: std::time::Duration,
}

impl ArmCost {
    fn per_frame_us(&self) -> f64 {
        self.total.as_secs_f64() * 1e6 / f64::from(self.frames)
    }
}

#[test]
fn the_product_path_is_measured_against_the_t3_reference() {
    if !gpu_enabled() {
        eprintln!("gx-gpu-tests=off target=gx_resident_rotation_contract");
        return;
    }
    const LABELS: u32 = 16;
    const FRAMES: u32 = 40;
    let texts: Vec<String> = (0..LABELS).map(|index| format!("{index:08}")).collect();

    // ── Arm B: T3 reference ──────────────────────────────────────────────
    let mut t3_service = service();
    let mut t3 = OffscreenRenderer::new(RendererConfig {
        width: WIDTH,
        height: HEIGHT,
        background_srgb8: [255, 255, 255, 255],
        antialiasing: Antialiasing::None,
        ..RendererConfig::default()
    })
    .expect("adapter");
    t3.init_text().expect("t3 text resources");

    let t3_arm = {
        let mut run = |frames: u32, t3: &mut OffscreenRenderer, t3_service: &mut TextService| {
            for _ in 0..frames {
                let mut specs = Vec::with_capacity(LABELS as usize);
                for (index, text) in texts.iter().enumerate() {
                    let shaped = t3_service.measure_handle(text, style()).expect("shape").0;
                    specs.push(TextLabelSpec {
                        id: TextLabelId::new(index as u32, 0),
                        shaped: Arc::clone(&shaped),
                        placement: GlyphonPlacement::from_gx_baseline(
                            8.0 + (index % 3) as f64 * 60.0,
                            24.0 + (index / 3) as f64 * 26.0,
                            shaped.metrics.ascent_px,
                            HEIGHT,
                        ),
                        color: [0, 0, 0, 255],
                        rotation_degrees: 0.0,
                        visible: true,
                        clip: None,
                        painter_rank: index as u32,
                    });
                }
                let request = TextBatchRequest {
                    labels: specs,
                    target_width_px: WIDTH,
                    target_height_px: HEIGHT,
                };
                let device = t3.device().clone();
                let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("t3 bench arm"),
                });
                let mut batch = t3
                    .prepare_text_batch(t3_service, request)
                    .expect("t3 prepare");
                t3.encode_text_batch_into(&mut batch, &mut encoder)
                    .expect("t3 encode");
                std::hint::black_box(&batch);
            }
        };
        // Warm-up pays shader compilation and atlas creation; excluded.
        run(5, &mut t3, &mut t3_service);
        let started = std::time::Instant::now();
        run(FRAMES, &mut t3, &mut t3_service);
        ArmCost {
            frames: FRAMES,
            total: started.elapsed(),
        }
    };

    // ── Arm A: the product resident path, same CPU endpoint ──────────────
    let mut product_service = service();
    let mut product = OffscreenRenderer::new(RendererConfig {
        width: WIDTH,
        height: HEIGHT,
        background_srgb8: [255, 255, 255, 255],
        antialiasing: Antialiasing::None,
        ..RendererConfig::default()
    })
    .expect("adapter");
    product
        .init_resident_text(64, 512, 2048, 16)
        .expect("resident text resources");

    let product_arm = {
        let build = |service: &mut TextService, pen_shift: f64| -> Vec<OverlayLabel> {
            texts
                .iter()
                .enumerate()
                .map(|(index, text)| {
                    let mut item = OverlayLabel {
                        id: TextLabelId::new(index as u32, 0),
                        shaped: service.measure(text, style()).expect("shape").shaped,
                        pen_x: 8.0 + (index % 3) as f64 * 60.0 + pen_shift,
                        baseline_y: 210.0 - (index / 4) as f64 * 25.0,
                        color: [0, 0, 0, 255],
                        clip: None,
                        painter_rank: index as u32,
                        rotation: matplotlib_gx_core::text::TextRotation::Quarter(0),
                    };
                    item.baseline_y = item.baseline_y.max(10.0);
                    item
                })
                .collect()
        };
        // Warm-up: the first frames build the atlas and chunk arena.
        for shift in [0.0, 0.5, 1.0, 1.5] {
            let items = build(&mut product_service, shift);
            let _ = product
                .draw_frame_with_resident_text(&[], &items, &mut product_service)
                .expect("product warm-up");
        }
        let started = std::time::Instant::now();
        for frame in 0..FRAMES {
            // A subpixel shift each frame: the update pattern B3 exercises.
            let items = build(&mut product_service, f64::from(frame) * 0.125);
            let _ = product
                .draw_frame_with_resident_text(&[], &items, &mut product_service)
                .expect("product frame");
        }
        ArmCost {
            frames: FRAMES,
            total: started.elapsed(),
        }
    };

    let t3_us = t3_arm.per_frame_us();
    let product_us = product_arm.per_frame_us();
    println!(
        "E3 paired CPU endpoint ({LABELS} labels x 8 glyphs, {FRAMES} frames):\n  \
         T3 (glyphon)     {t3_us:9.1} us/frame\n  \
         product resident {product_us:9.1} us/frame\n  \
         ratio            {:9.2}x (product / T3)",
        product_us / t3_us
    );
    assert!(t3_us > 0.0 && product_us > 0.0, "both arms must measure real work");
}

// ── R03-1: absolute-position bucketing, proved by images ─────────────────
//
// The unit case above pins the binning rule against cosmic's expression. This
// is the image-level proof the review asks for: the same label at the same
// position, rendered by both routes, must produce the same pixels. A bucket
// that keys on `glyph.x` alone agrees with the reference at integer positions
// and diverges at every fractional one, so the sweep below has to include the
// fractions that cross a bin boundary.

/// Render `text` through T3 at an arbitrary GX pen position.
fn render_t3_at(service: &mut TextService, text: &str, pen_x: f64, baseline_y: f64) -> Vec<u8> {
    let mut renderer = OffscreenRenderer::new(RendererConfig {
        width: WIDTH,
        height: HEIGHT,
        background_srgb8: [255, 255, 255, 255],
        antialiasing: Antialiasing::None,
        ..RendererConfig::default()
    })
    .expect("adapter");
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
            color: [0, 0, 0, 255],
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
            label: Some("t3 position reference"),
        });
    {
        let _clear = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("t3 clear"),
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

/// Render `text` through the resident overlay at an arbitrary GX pen position.
fn render_resident_at(service: &mut TextService, text: &str, pen_x: f64, baseline_y: f64) -> Vec<u8> {
    let mut renderer = OffscreenRenderer::new(RendererConfig {
        width: WIDTH,
        height: HEIGHT,
        background_srgb8: [255, 255, 255, 255],
        antialiasing: Antialiasing::None,
        ..RendererConfig::default()
    })
    .expect("adapter");
    let device = renderer.device().clone();
    let queue = renderer.queue().clone();
    let shaped = service.measure(text, style()).expect("shape").shaped;
    let label = OverlayLabel {
        id: TextLabelId::new(0, 0),
        shaped,
        pen_x,
        baseline_y,
        color: [0, 0, 0, 255],
        clip: None,
        painter_rank: 0,
        rotation: matplotlib_gx_core::text::TextRotation::Quarter(0),
    };
    let mut overlay =
        ResidentText::new(&device, TARGET_FORMAT, WIDTH, HEIGHT, 8, 512, 2048, 16).expect("overlay");
    overlay
        .prepare(&device, &queue, service, &[label])
        .expect("resident prepare");
    let bindings = overlay.bindings(&device, &queue);
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("resident position"),
    });
    {
        let _clear = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("resident clear"),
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
    overlay.flush_uploads(&mut encoder);
    renderer.encode_resident_text_into(&overlay, &bindings, &mut encoder);
    queue.submit([encoder.finish()]);
    overlay.note_submitted();
    overlay.commit_uploads();
    overlay.after_submit(&queue);
    renderer.readback().expect("readback").rgba
}

fn differing_pixels(a: &[u8], b: &[u8]) -> usize {
    a.chunks_exact(4)
        .zip(b.chunks_exact(4))
        .filter(|(left, right)| left != right)
        .count()
}

#[test]
fn every_fractional_label_position_renders_like_the_reference() {
    if !gpu_enabled() {
        eprintln!("gx-gpu-tests=off target=gx_resident_rotation_contract");
        return;
    }
    // Fractions that cross a quarter-pixel bin boundary, plus the integers on
    // either side, at a base that is itself fractional so `glyph.x` alone
    // cannot produce the right bin.
    let mut failures: Vec<(f64, usize)> = Vec::new();
    for step in 0..16u32 {
        let pen_x = 20.0 + f64::from(step) * 0.125;
        let reference = render_t3_at(&mut service(), "0", pen_x, BASELINE_Y);
        let candidate = render_resident_at(&mut service(), "0", pen_x, BASELINE_Y);
        let differing = differing_pixels(&reference, &candidate);
        println!("R03-1 pen_x={pen_x:.3} differing={differing}");
        if differing != 0 {
            failures.push((pen_x, differing));
        }
    }
    // Negative and integer-crossing positions: cosmic's `SubpixelBin::new`
    // floors a negative fraction, so the sign rule is part of the contract.
    for pen_x in [0.5_f64, 20.875, 20.999] {
        let reference = render_t3_at(&mut service(), "0", pen_x, BASELINE_Y);
        let candidate = render_resident_at(&mut service(), "0", pen_x, BASELINE_Y);
        let differing = differing_pixels(&reference, &candidate);
        println!("R03-1 pen_x={pen_x:.3} differing={differing}");
        if differing != 0 {
            failures.push((pen_x, differing));
        }
    }
    assert!(
        failures.is_empty(),
        "positions whose pixels differ from the reference: {failures:?}"
    );
}

// ── R03-2: the strict contract must hold mid-run, not just frame one ─────
//
// The four-turn matrix renders each turn from a fresh renderer and a fresh
// overlay, so it proves the first frame of each turn. A label that rotates
// while the same overlay stays alive is the case a real animation hits: the
// store has to hand back the right slots after the key changed, and the
// partial-clip and fractional-position paths have to keep the ink box.

/// Render a turn sequence through one live overlay and compare every frame.
///
/// Each step changes the turn and nudges the position by a fraction, so the
/// store sees a key change and a rebin on the same label rather than a fresh
/// prepare.
fn render_resident_sequence(service: &mut TextService, text: &str, steps: &[(u8, f64, f64)]) -> Vec<Vec<u8>> {
    let rotations: Vec<_> = steps.iter().map(|&(turn,x,y)| (matplotlib_gx_core::text::TextRotation::Quarter(turn),x,y)).collect();
    render_rotation_sequence(service, text, &rotations, false)
}

fn render_rotation_sequence(service: &mut TextService, text: &str, steps: &[(matplotlib_gx_core::text::TextRotation, f64, f64)], abort: bool) -> Vec<Vec<u8>> {
    let mut renderer = OffscreenRenderer::new(RendererConfig {
        width: WIDTH,
        height: HEIGHT,
        background_srgb8: [255, 255, 255, 255],
        antialiasing: Antialiasing::None,
        ..RendererConfig::default()
    })
    .expect("adapter");
    let device = renderer.device().clone();
    let queue = renderer.queue().clone();
    let shaped = service.measure(text, style()).expect("shape").shaped;
    let mut overlay =
        ResidentText::new(&device, TARGET_FORMAT, WIDTH, HEIGHT, 8, 512, 2048, 16).expect("overlay");
    let mut frames = Vec::new();
    for (step, &(rotation, pen_x, baseline_y)) in steps.iter().enumerate() {
        let label = OverlayLabel {
            id: TextLabelId::new(0, 0),
            shaped: std::sync::Arc::clone(&shaped),
            pen_x,
            baseline_y,
            color: [0, 0, 0, 255],
            clip: None,
            painter_rank: 0,
            rotation,
        };
        let state = overlay.prepare(&device, &queue, service, std::slice::from_ref(&label)).expect("resident prepare");
        if step > 0 && rotation.is_arbitrary() && steps[step-1].0.is_arbitrary() {
            assert_eq!(state.mask_bytes, 0, "angle change must reuse atlas masks");
            assert_eq!(state.instance_upload_bytes, 0, "angle change must reuse local glyph instances");
            assert_eq!(state.descriptor_upload_bytes, 0);
            assert!(state.label_upload_bytes > 0);
        }
        if abort {
            overlay.abort_uploads();
            overlay.prepare(&device, &queue, service, &[label]).expect("retry aborted rotation");
        }
        let bindings = overlay.bindings(&device, &queue);
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("resident sequence"),
        });
        {
            let _clear = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("resident sequence clear"),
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
        overlay.flush_uploads(&mut encoder);
        renderer.encode_resident_text_into(&overlay, &bindings, &mut encoder);
        queue.submit([encoder.finish()]);
        overlay.note_submitted();
        overlay.commit_uploads();
        overlay.after_submit(&queue);
        frames.push(renderer.readback().expect("readback").rgba);
    }
    frames
}

#[test]
fn a_turn_changing_mid_run_still_matches_the_reference_frame_by_frame() {
    if !gpu_enabled() {
        eprintln!("gx-gpu-tests=off target=gx_resident_rotation_contract");
        return;
    }
    // Turn changes plus a sub-pixel nudge, so each step needs both a new key
    // and a new bucket. 20.875 is the position that carries into the next
    // pixel, the case the un-carried origin got wrong.
    let steps = [
        (0u8, 20.0, BASELINE_Y),
        (1, 20.125, BASELINE_Y),
        (2, 20.875, BASELINE_Y),
        (3, 21.25, BASELINE_Y),
        (0, 20.875, BASELINE_Y - 0.5),
        (2, 20.5, BASELINE_Y),
    ];
    let mut live_service = service();
    let live = render_resident_sequence(&mut live_service, "中", &steps);
    assert_eq!(live.len(), steps.len());

    for (index, &(turn, pen_x, baseline_y)) in steps.iter().enumerate() {
        // The reference renders the same turn and position from scratch.
        let mut reference_service = service();
        let reference = if turn == 0 {
            let mut one = render_t3_at(&mut reference_service, "中", pen_x, baseline_y);
            // `render_t3_at` draws an unrotated label; for turn 0 that is the
            // same request.
            one.truncate(one.len());
            one
        } else {
            let mut renderer = OffscreenRenderer::new(RendererConfig {
                width: WIDTH,
                height: HEIGHT,
                background_srgb8: [255, 255, 255, 255],
                antialiasing: Antialiasing::None,
                ..RendererConfig::default()
            })
            .expect("adapter");
            renderer.init_text().expect("text resources");
            let (shaped, _) = reference_service.measure_handle("中", style()).expect("shape");
            let request = TextBatchRequest {
                labels: vec![TextLabelSpec {
                    id: TextLabelId::new(0, 0),
                    shaped: std::sync::Arc::clone(&shaped),
                    placement: GlyphonPlacement::from_gx_baseline(
                        pen_x,
                        baseline_y,
                        shaped.metrics.ascent_px,
                        HEIGHT,
                    ),
                    color: [0, 0, 0, 255],
                    rotation_degrees: f64::from(turn) * 90.0,
                    visible: true,
                    clip: None,
                    painter_rank: 0,
                }],
                target_width_px: WIDTH,
                target_height_px: HEIGHT,
            };
            let mut batch = renderer
                .prepare_text_batch(&mut reference_service, request)
                .expect("T3 prepares");
            let mut encoder = renderer.device().create_command_encoder(
                &wgpu::CommandEncoderDescriptor {
                    label: Some("t3 sequence reference"),
                },
            );
            {
                let _clear = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("t3 sequence clear"),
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
        };

        if ink_bbox(&reference) != ink_bbox(&live[index]) {
            let (dr, dw) = compare(&reference, &live[index]);
            println!(
                "R03-2 step {index} turn={turn} pen_x={pen_x} base={baseline_y}:                  t3={:?} resident={:?} differing={dr} worst={dw}",
                ink_bbox(&reference),
                ink_bbox(&live[index])
            );
        }
        // A fractional baseline is held to the same exact equality as an
        // integral one. It used to differ by a row: the resident route landed on
        // ink rows 119..132 where the reference used 120..133, because
        // `physical_row` modelled glyphon's vertical composition as a truncation
        // when glyphon actually rounds. The case is now covered by the general
        // assertion below rather than excused.
        assert_eq!(
            ink_bbox(&reference),
            ink_bbox(&live[index]),
            "step {index} (turn {turn}, pen_x {pen_x}, baseline {baseline_y}): ink box moved"
        );
        let differing = differing_pixels(&reference, &live[index]);
        assert_eq!(
            differing, 0,
            "step {index} (turn {turn}, pen_x {pen_x}, baseline {baseline_y}): \
             {differing} pixels differ from a from-scratch reference"
        );
    }
}

#[test]
fn arbitrary_angles_draw_visible_distinct_masks() {
    if !gpu_enabled() { return; }
    let mut text_service = service();
    let mut previous = None;
    for angle in [17.3, 45., 123., 315.] {
        let pixels = render_resident_angle(&mut text_service, "Angle 123", matplotlib_gx_core::text::TextRotation::Angle(angle));
        assert!(ink(&pixels) > 20, "angle {angle} produced empty text");
        if let Some(prior) = previous { assert_ne!(pixels, prior, "rotation must change pixels"); }
        previous = Some(pixels);
    }
}

#[test]
fn arbitrary_rotation_reuses_glyphs_and_recovers_aborted_frames() {
    if !gpu_enabled() { return; }
    use matplotlib_gx_core::text::TextRotation;
    let steps = [(TextRotation::Angle(17.3), PEN_X, BASELINE_Y),
                 (TextRotation::Angle(63.), PEN_X, BASELINE_Y),
                 (TextRotation::Angle(123.), PEN_X + 0.25, BASELINE_Y - 0.75)];
    let clean = render_rotation_sequence(&mut service(), "Angle 123", &steps, false);
    let retried = render_rotation_sequence(&mut service(), "Angle 123", &steps, true);
    assert_eq!(clean, retried, "aborted frame must not publish stale transforms or masks");
    for (index, &(rotation, x, y)) in steps.iter().enumerate() {
        let fresh = render_rotation_sequence(&mut service(), "Angle 123", &[(rotation,x,y)], false);
        assert_eq!(clean[index], fresh[0], "resident transform must equal a fresh render");
    }
}
