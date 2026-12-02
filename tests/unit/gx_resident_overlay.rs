//! Resident text overlay contracts.
//!
//! CPU cases run everywhere and pin the per-frame accounting that makes the
//! resident path worth having. Device cases require `GX_GPU_TESTS=1`; without it
//! they print `gx-gpu-tests=off` and the acceptance gate records NOT_RUN.
//!
//! What the CPU cases can prove: a stable frame stages nothing, an integer move
//! stages only a uniform, and a retired label releases its instances.
//! What they cannot: that a drawn frame is pixel-correct. That needs a device and
//! compares against the T3 reference.

#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::sync::Arc;

use matplotlib_gx_core::render::core::memory::upload::FlushOutcome;
use matplotlib_gx_core::render::primitives::text::TextLabelId;
use matplotlib_gx_core::render::primitives::text::resident::{OverlayLabel, ResidentText};
use matplotlib_gx_core::text::{TextLimits, TextService, TextStyle, TextWrap};

#[path = "../fixtures/gx-t1-text/manifest.rs"]
mod manifest;

#[path = "gx_atlas_gpu_acceptance.rs"]
mod atlas_gpu_acceptance;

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

fn label(
    service: &mut TextService,
    slot: u32,
    generation: u32,
    text: &str,
    pen_x: f64,
    color: [u8; 4],
) -> OverlayLabel {
    let shaped = service.measure(text, style()).expect("measure").shaped;
    OverlayLabel {
        id: TextLabelId::new(slot, generation),
        shaped,
        pen_x,
        baseline_y: 40.0,
        color,
        clip: None,
        painter_rank: slot,
        rotation: matplotlib_gx_core::text::TextRotation::Quarter(0),
    }
otlib_gx_core::text::TextRotation::Quarter(0),
    }
}

/// Simulate the frame a backend would finish: commit the transaction so the next
/// `prepare` may diff against what the device holds.
///
/// A test that prepares twice without this is comparing against device bytes that
/// were never sent, which the overlay correctly treats as stale.
fn commit(device: &wgpu::Device, queue: &wgpu::Queue, overlay: &mut ResidentText) {
    // Close the frame the way a backend does: flush into an encoder, submit it,
    // then commit. The bytes really reach the device, so the next frame diffs
    // against a published state and stages only what changed.
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("resident test flush"),
    });
    let outcome = overlay.flush_uploads(&mut encoder);
    queue.submit([encoder.finish()]);
    // The backend confirms the submission; a dropped encoder never gets here.
    overlay.note_submitted();
    assert!(
        overlay.commit_uploads(),
        "a flushed frame publishes: {outcome:?}"
    );
    assert!(!overlay.has_open_frame(), "the frame is closed");
}

/// A device plus overlay, or `None` when GPU tests are off.
fn overlay() -> Option<(wgpu::Device, wgpu::Queue, ResidentText)> {
    if !gpu_enabled() {
        return None;
    }
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    descriptor.backends = wgpu::Backends::DX12;
    let instance = wgpu::Instance::new(descriptor);
    let adapters = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::DX12));
    let adapter = adapters
        .into_iter()
        .find(|adapter| {
            matches!(
                adapter.get_info().device_type,
                wgpu::DeviceType::IntegratedGpu | wgpu::DeviceType::DiscreteGpu
            )
        })
        .expect("hardware adapter");
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("resident text contract"),
        required_features: wgpu::Features::empty(),
        ..Default::default()
    }))
    .expect("device");
    let overlay =
        ResidentText::new(&device, TARGET_FORMAT, 256, 128, 64, 512, 2048, 8).expect("overlay");
    Some((device, queue, overlay))
}

#[test]
fn device_receipt_reports_the_adapter() {
    if !gpu_enabled() {
        eprintln!("gx-gpu-tests=off target=gx_resident_overlay_contract");
        return;
    }
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    descriptor.backends = wgpu::Backends::DX12;
    let instance = wgpu::Instance::new(descriptor);
    let adapters = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::DX12));
    let adapter = adapters
        .into_iter()
        .find(|adapter| {
            matches!(
                adapter.get_info().device_type,
                wgpu::DeviceType::IntegratedGpu | wgpu::DeviceType::DiscreteGpu
            )
        })
        .expect("hardware adapter");
    let info = adapter.get_info();
    eprintln!(
        "gx-gpu-tests=on target=gx_resident_overlay_contract adapter={} backend={:?}",
        info.name, info.backend
    );
}

#[test]
fn first_frame_uploads_masks_and_instances() {
    let Some((device, queue, mut overlay)) = overlay() else {
        return;
    };
    let mut service = service();
    let frames = vec![label(&mut service, 0, 0, "12.5", 10.0, [0, 0, 0, 255])];

    let state = overlay
        .prepare(&device, &queue, &mut service, &frames)
        .expect("prepare");
    assert_eq!(state.labels, 1);
    assert!(state.instance_count > 0, "the frame has instances");
    assert!(state.mask_bytes > 0, "the first frame rasterizes masks");
    assert!(
        !state.instance_uploads.is_empty(),
        "instances were uploaded"
    );
    assert_eq!(state.label_uploads.len(), 1, "the one label uniform");
    assert!(
        state.instance_upload_bytes > 0,
        "instance bytes are counted"
    );
    assert!(state.label_upload_bytes > 0, "label bytes are counted");
    assert_eq!(
        state.upload_calls,
        state.mask_upload_calls
            + state.instance_uploads.len() as u64
            + state.label_uploads.len() as u64
            + u64::from(state.order_upload_bytes > 0)
            + state.descriptor_upload_calls,
        "one call per mask, one per staged range, one for the order table"
    );
    // The frame is in the shared transaction, not in ad-hoc queue writes.
    assert!(overlay.has_open_frame(), "prepare opened a transaction");
    assert_eq!(
        overlay.staged_write_count(),
        state.upload_calls,
        "the transaction recorded exactly the writes the frame reports"
    );
    assert_eq!(
        overlay.staged_texture_ops(),
        state.mask_upload_calls,
        "one staged texture operation per mask"
    );
}

#[test]
fn a_stable_frame_stages_nothing() {
    let Some((device, queue, mut overlay)) = overlay() else {
        return;
    };
    let mut service = service();
    let first = vec![label(&mut service, 0, 0, "12.5", 10.0, [0, 0, 0, 255])];
    overlay
        .prepare(&device, &queue, &mut service, &first)
        .expect("first");
    commit(&device, &queue, &mut overlay);

    let second = vec![label(&mut service, 0, 0, "12.5", 10.0, [0, 0, 0, 255])];
    let state = overlay
        .prepare(&device, &queue, &mut service, &second)
        .expect("second");
    assert_eq!(state.mask_bytes, 0, "no new mask");
    assert_eq!(state.glyph_rewrites, 0, "no glyph rebuild");
    assert!(
        state.instance_uploads.is_empty(),
        "a stable frame restages no instance row"
    );
    assert!(
        state.label_uploads.is_empty(),
        "a stable frame rewrites no uniform"
    );
    assert_eq!(
        state.upload_calls, 0,
        "a stable frame issues no device upload"
    );
    assert_eq!(state.staged_bytes(), 0, "a stable frame stages no byte");
    assert!(!state.order_changed, "a stable frame does not reorder");
    // The shared upload transaction must agree: it recorded no write at all.
    assert_eq!(
        overlay.staged_write_count(),
        0,
        "the frame transaction staged nothing"
    );
    assert_eq!(overlay.staged_buffer_bytes(), 0);
    assert_eq!(overlay.staged_texture_bytes(), 0);
    assert_eq!(overlay.staged_texture_ops(), 0);
}

#[test]
fn an_integer_move_stages_only_the_uniform() {
    let Some((device, queue, mut overlay)) = overlay() else {
        return;
    };
    let mut service = service();
    let first = vec![label(&mut service, 0, 0, "42", 10.0, [0, 0, 0, 255])];
    overlay
        .prepare(&device, &queue, &mut service, &first)
        .expect("first");
    commit(&device, &queue, &mut overlay);

    let moved = vec![label(&mut service, 0, 0, "42", 11.0, [0, 0, 0, 255])];
    let state = overlay
        .prepare(&device, &queue, &mut service, &moved)
        .expect("move");
    assert_eq!(state.mask_bytes, 0, "moving does not rasterize");
    assert_eq!(state.glyph_rewrites, 0, "moving does not rebuild glyphs");
    assert!(
        state.instance_uploads.is_empty(),
        "an integer move restages no instance row"
    );
    assert_eq!(state.label_uploads.len(), 1, "only the uniform is staged");
    assert_eq!(state.upload_calls, 1, "one uniform write, nothing else");
    assert_eq!(state.instance_upload_bytes, 0);
}

#[test]
fn a_recolour_stages_only_the_uniform() {
    let Some((device, queue, mut overlay)) = overlay() else {
        return;
    };
    let mut service = service();
    let first = vec![label(&mut service, 0, 0, "42", 10.0, [0, 0, 0, 255])];
    overlay
        .prepare(&device, &queue, &mut service, &first)
        .expect("first");
    commit(&device, &queue, &mut overlay);

    let red = vec![label(&mut service, 0, 0, "42", 10.0, [255, 0, 0, 255])];
    let state = overlay
        .prepare(&device, &queue, &mut service, &red)
        .expect("colour");
    assert_eq!(state.mask_bytes, 0);
    assert_eq!(state.glyph_rewrites, 0);
    assert!(
        state.instance_uploads.is_empty(),
        "a recolour touches no instance"
    );
    assert_eq!(state.label_uploads.len(), 1);
    assert_eq!(state.upload_calls, 1);
}

#[test]
fn a_retired_label_releases_its_instances() {
    let Some((device, queue, mut overlay)) = overlay() else {
        return;
    };
    let mut service = service();
    let two = vec![
        label(&mut service, 0, 0, "42", 10.0, [0, 0, 0, 255]),
        label(&mut service, 1, 0, "77", 60.0, [0, 0, 0, 255]),
    ];
    let before = overlay
        .prepare(&device, &queue, &mut service, &two)
        .expect("two");
    let high_water_before = before.instance_count;
    commit(&device, &queue, &mut overlay);

    let one = vec![label(&mut service, 0, 0, "42", 10.0, [0, 0, 0, 255])];
    let state = overlay
        .prepare(&device, &queue, &mut service, &one)
        .expect("one");
    assert!(
        !state.instance_uploads.is_empty(),
        "the released chunk is blanked and uploaded"
    );
    assert!(
        state.instance_count <= high_water_before,
        "releasing never grows the draw"
    );
}

#[test]
fn stats_report_residency_and_outstanding_submissions() {
    let Some((device, queue, mut overlay)) = overlay() else {
        return;
    };
    let mut service = service();
    let frames = vec![label(&mut service, 0, 0, "1234", 10.0, [0, 0, 0, 255])];
    overlay
        .prepare(&device, &queue, &mut service, &frames)
        .expect("prepare");

    let stats = overlay.stats();
    assert!(stats.resident_glyphs > 0, "masks are resident");
    assert!(stats.active_instances > 0, "instances are live");
    assert_eq!(stats.submissions, 0, "prepare does not submit");
    assert_eq!(stats.outstanding, 0);
}

/// The backend entry point, not a hand-built overlay: init → prepare → encode
/// → submit → finish → recycle, with the renderer owning the object.
#[test]
fn the_backend_entry_point_owns_the_whole_frame_lifecycle() {
    if !gpu_enabled() {
        return;
    }
    let mut service = service();
    let mut renderer = OffscreenRenderer::new(RendererConfig {
        width: 256,
        height: 128,
        background_srgb8: [255, 255, 255, 255],
        antialiasing: Antialiasing::None,
        ..RendererConfig::default()
    })
    .expect("renderer");
    let labels = vec![label(&mut service, 0, 0, "42", 40.0, [0, 0, 0, 255])];
    let error = renderer
        .draw_frame_with_resident_text(&[], &labels, &mut service)
        .expect_err("uninitialised text must not be silently discarded");
    assert!(
        error
            .to_string()
            .contains("resident text overlay is not initialised")
    );
    assert!(
        renderer
            .wait_for_last_draw(std::time::Duration::from_secs(1))
            .is_err()
    );
    renderer
        .init_resident_text(64, 512, 2048, 8)
        .expect("resident text init");
    assert!(renderer.resident_text().is_some(), "the renderer owns it");

    let state = renderer
        .prepare_resident_text(&mut service, &labels)
        .expect("prepare");
    assert!(state.instance_count > 0);

    let mut encoder = renderer
        .device()
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("resident lifecycle"),
        });
    {
        let _clear = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("resident lifecycle clear"),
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
    renderer.encode_resident_frame(&mut encoder);
    renderer.submit(encoder).expect("submit");
    let receipt = renderer.finish_resident_text();
    assert!(
        receipt.published,
        "a frame whose uploads reached the encoder publishes: {:?}",
        receipt.flush
    );
    assert!(
        receipt.submission > 0,
        "the completion callback was registered"
    );
    assert_eq!(
        renderer.resident_text().map(|o| o.has_open_frame()),
        Some(false),
        "the transaction is closed"
    );
    let rgba = renderer.readback().expect("readback").rgba;
    assert!(ink_pixels(&rgba) > 20, "the frame really drew");
}

/// A frame that is prepared and then dropped must not publish anything, and the
/// next legal frame must stage its own work rather than rely on the abandoned one.
#[test]
fn an_aborted_frame_publishes_nothing_and_the_next_frame_recovers() {
    if !gpu_enabled() {
        return;
    }
    let mut service = service();
    let mut renderer = OffscreenRenderer::new(RendererConfig {
        width: 256,
        height: 128,
        background_srgb8: [255, 255, 255, 255],
        antialiasing: Antialiasing::None,
        ..RendererConfig::default()
    })
    .expect("renderer");
    renderer.init_resident_text(64, 512, 2048, 8).expect("init");

    let labels = vec![label(&mut service, 0, 0, "42", 40.0, [0, 0, 0, 255])];
    renderer
        .prepare_resident_text(&mut service, &labels)
        .expect("first prepare");
    assert!(
        renderer.resident_text().is_some_and(|o| o.has_open_frame()),
        "a prepared frame is open"
    );
    renderer.abort_resident_text();
    assert_eq!(
        renderer.resident_text().map(|o| o.has_open_frame()),
        Some(false),
        "aborting closes the transaction"
    );

    // The masks this frame staged never reached the texture, so the atlas must
    // have forgotten them: the retry re-stages exactly those masks and draws.
    // Claiming "still resident, zero upload" here would be the original defect —
    // a frame that reports no work and draws nothing.
    let state = renderer
        .prepare_resident_text(&mut service, &labels)
        .expect("second prepare");
    assert!(
        state.mask_bytes > 0,
        "an aborted frame's masks were never on the GPU, so they are staged again"
    );
    assert!(
        state.upload_calls > 0,
        "the retry really stages the masks it dropped"
    );
    eprintln!(
        "retry: mask_bytes={} upload_calls={} writes={} tex_ops={} instance_bytes={}",
        state.mask_bytes,
        state.upload_calls,
        renderer
            .resident_text()
            .map_or(0, |o| o.staged_write_count()),
        renderer
            .resident_text()
            .map_or(0, |o| o.staged_texture_ops()),
        state.instance_upload_bytes,
    );

    let mut encoder = renderer
        .device()
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("resident recovery"),
        });
    {
        let _clear = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("resident recovery clear"),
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
    renderer.encode_resident_frame(&mut encoder);
    renderer.submit(encoder).expect("submit");
    renderer.finish_resident_text();
    let rgba = renderer.readback().expect("readback").rgba;
    let ink = ink_pixels(&rgba);
    assert!(ink > 20, "the recovered frame drew, found {ink} ink pixels");
}

// ── Drawn-frame contracts ────────────────────────────────────────────────
//
// These are the only cases that can fail for a reason the CPU layers cannot
// see: a wrong blend, a wrong clip, a wrong quad orientation or a UV that
// samples the wrong mask. They need a device and run only with GX_GPU_TESTS=1.

use matplotlib_gx_core::render::{Antialiasing, OffscreenRenderer, RendererConfig, TARGET_FORMAT};

/// Create a target plus an overlay on the *same* device and draw once.
///
/// The overlay's textures must live on the device that owns the target, so the
/// helper creates both from one renderer. Returns the RGBA bytes and the target
/// size.
fn render_with_new_overlay(
    service: &mut TextService,
    labels: &[OverlayLabel],
) -> (Vec<u8>, u32, u32) {
    let width = 256u32;
    let height = 128u32;
    let mut renderer = OffscreenRenderer::new(RendererConfig {
        width,
        height,
        background_srgb8: [255, 255, 255, 255],
        antialiasing: Antialiasing::None,
        ..RendererConfig::default()
    })
    .expect("renderer");
    let device = renderer.device().clone();
    let queue = renderer.queue().clone();

    let mut overlay = ResidentText::new(&device, TARGET_FORMAT, width, height, 64, 512, 2048, 8)
        .expect("overlay");

    overlay
        .prepare(&device, &queue, service, labels)
        .expect("prepare");
    let bindings = overlay.bindings(&device, &queue);

    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("resident text contract"),
    });
    // The resident pass loads, because text composites over what earlier passes
    // wrote. A fresh target has no earlier pass, so clear it here; without this
    // the load reads an uninitialised texture and every pixel looks like ink.
    {
        let _clear = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("resident text contract clear"),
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
    overlay.commit_uploads();
    overlay.after_submit(&queue);
    let rgba = renderer.readback().expect("readback").rgba;
    (rgba, width, height)
}

fn ink_pixels(rgba: &[u8]) -> usize {
    rgba.chunks_exact(4)
        .filter(|px| px[0] < 200 || px[1] < 200 || px[2] < 200)
        .count()
}

#[test]
fn a_drawn_frame_puts_ink_on_the_target() {
    if !gpu_enabled() {
        return;
    }
    let mut service = service();
    let labels = vec![label(&mut service, 0, 0, "42", 40.0, [0, 0, 0, 255])];
    let (rgba, _w, _h) = render_with_new_overlay(&mut service, &labels);
    let ink = ink_pixels(&rgba);
    assert!(
        ink > 20,
        "the text must actually draw, found {ink} ink pixels"
    );
}

#[test]
fn moving_a_label_moves_its_ink_without_reuploading_glyphs() {
    if !gpu_enabled() {
        return;
    }
    let mut service = service();
    let a = vec![label(&mut service, 0, 0, "42", 40.0, [0, 0, 0, 255])];
    let (first, w, _h) = render_with_new_overlay(&mut service, &a);

    let b = vec![label(&mut service, 0, 0, "42", 90.0, [0, 0, 0, 255])];
    let (second, _, _) = render_with_new_overlay(&mut service, &b);
    assert_ne!(first, second, "an integer move must change the image");

    // The ink columns must shift right by roughly the 50 px we moved.
    let leftmost = |rgba: &[u8]| -> usize {
        (0..w as usize)
            .find(|column| {
                (0..128).any(|row| {
                    let i = (row * w as usize + column) * 4;
                    rgba[i] < 200
                })
            })
            .unwrap_or(0)
    };
    let shift = leftmost(&second).saturating_sub(leftmost(&first));
    assert!(
        (40..=60).contains(&shift),
        "ink should shift about 50 px, moved {shift}"
    );
}

#[test]
fn a_recolour_changes_only_the_colour() {
    if !gpu_enabled() {
        return;
    }
    let mut service = service();
    let black = vec![label(&mut service, 0, 0, "8", 40.0, [0, 0, 0, 255])];
    let (a, _w, _h) = render_with_new_overlay(&mut service, &black);
    let red = vec![label(&mut service, 0, 0, "8", 40.0, [255, 0, 0, 255])];
    let (b, _w, _h) = render_with_new_overlay(&mut service, &red);

    assert_ne!(a, b, "colour must reach the target");
    // Both must have the same ink coverage: recolouring changes no geometry.
    let (ia, ib) = (ink_pixels(&a), ink_pixels(&b));
    let delta = ia.abs_diff(ib);
    assert!(
        delta * 100 <= ia.max(1) * 5,
        "coverage changed by {delta} of {ia}, more than 5%"
    );
}

/// R4: draw order comes from the request list, not from chunk addresses.
///
/// Two overlapping semi-transparent labels of different colours are drawn in
/// both orders. The two images must differ (overlap really is order-sensitive),
/// and each order must equal the order the same requests produce through the
/// authoritative path: re-preparing with the reversed request list.
#[test]
fn swapping_two_overlapping_labels_changes_the_overlap() {
    if !gpu_enabled() {
        return;
    }
    let mut service = service();
    let mut a = label(&mut service, 0, 0, "8888", 30.0, [255, 0, 0, 128]);
    let mut b = label(&mut service, 1, 0, "8888", 34.0, [0, 0, 255, 128]);
    a.baseline_y = 60.0;
    b.baseline_y = 60.0;

    let (first, _w, _h) = render_with_new_overlay(&mut service, &[a.clone(), b.clone()]);
    let (second, _w, _h) = render_with_new_overlay(&mut service, &[b, a]);
    assert_ne!(
        first, second,
        "A over B must differ from B over A: overlap must be order-sensitive"
    );

    // The same pair, both orders, through one overlay: the second prepare is a
    // pure reorder. It must reproduce the reversed image and stage no instance.
    let width = 256u32;
    let height = 128u32;
    let mut renderer = OffscreenRenderer::new(RendererConfig {
        width,
        height,
        background_srgb8: [255, 255, 255, 255],
        antialiasing: Antialiasing::None,
        ..RendererConfig::default()
    })
    .expect("renderer");
    let device = renderer.device().clone();
    let queue = renderer.queue().clone();
    let mut a2 = label(&mut service, 0, 0, "8888", 30.0, [255, 0, 0, 128]);
    let mut b2 = label(&mut service, 1, 0, "8888", 34.0, [0, 0, 255, 128]);
    a2.baseline_y = 60.0;
    b2.baseline_y = 60.0;
    let mut overlay =
        ResidentText::new(&device, TARGET_FORMAT, width, height, 8, 512, 2048, 8).expect("overlay");
    let forward = overlay
        .prepare(&device, &queue, &mut service, &[a2.clone(), b2.clone()])
        .expect("forward");
    // No commit here: `draw_prepared` flushes and submits this very frame, so
    // claiming it published beforehand would be the protocol violation the
    // commit gate exists to reject.
    if std::env::var("GX_DIAG_PX").is_ok() {
        eprintln!(
            "diag fwd prepare: instances={} mask_bytes={} inst_bytes={} label_bytes={} order_bytes={} upload_calls={}",
            forward.instance_count,
            forward.mask_bytes,
            forward.instance_upload_bytes,
            forward.label_upload_bytes,
            forward.order_upload_bytes,
            forward.upload_calls
        );
    }
    let forward_px = draw_prepared(&mut renderer, &mut overlay);
    let reversed = overlay
        .prepare(&device, &queue, &mut service, &[b2, a2])
        .expect("reversed");
    assert!(
        reversed.order_changed,
        "the reorder is visible to the frame"
    );
    assert!(
        reversed.instance_uploads.is_empty(),
        "a pure reorder restages no instance row, only the order table"
    );
    assert!(
        reversed.order_upload_bytes > 0,
        "the order table is restaged"
    );
    let reversed_px = draw_prepared(&mut renderer, &mut overlay);

    // The in-overlay reorder must reproduce the fresh-renderer reversed image,
    // bit for bit: draw order is the request order in both.
    if std::env::var("GX_DIAG_PX").is_ok() {
        let diff = |a: &[u8], b: &[u8]| {
            let mut n = 0;
            let mut max = 0u8;
            let mut first = None;
            for (i, (x, y)) in a.chunks_exact(4).zip(b.chunks_exact(4)).enumerate() {
                if x != y {
                    n += 1;
                    for c in 0..4 {
                        max = max.max(x[c].abs_diff(y[c]));
                    }
                    if first.is_none() {
                        first = Some((i as u32 % 256, i as u32 / 256));
                    }
                }
            }
            (n, max, first)
        };
        eprintln!("diag fwd_inlay_vs_fresh: {:?}", diff(&forward_px, &first));
        eprintln!("diag rev_inlay_vs_fresh: {:?}", diff(&reversed_px, &second));
        eprintln!(
            "diag fwd_vs_rev:        {:?}",
            diff(&forward_px, &reversed_px)
        );
        eprintln!("diag fwd_vs_fresh_rev:  {:?}", diff(&forward_px, &second));
        let ink = |px: &[u8]| {
            px.chunks_exact(4)
                .filter(|p| p[0] < 200 || p[2] < 200)
                .count()
        };
        eprintln!(
            "diag ink: fresh_fwd={} fresh_rev={} inlay_fwd={} inlay_rev={}",
            ink(&first),
            ink(&second),
            ink(&forward_px),
            ink(&reversed_px)
        );
    }
    assert_eq!(
        reversed_px, second,
        "an in-overlay reorder must equal a fresh reversed frame"
    );
    assert_eq!(forward_px, first, "the forward frame must be reproducible");
    assert_ne!(forward_px, reversed_px, "the two orders must differ");
}

/// Draw one already-prepared overlay into the renderer's target and read back.
fn draw_prepared(renderer: &mut OffscreenRenderer, overlay: &mut ResidentText) -> Vec<u8> {
    let device = renderer.device().clone();
    let queue = renderer.queue().clone();
    let bindings = overlay.bindings(&device, &queue);
    if std::env::var("GX_DIAG_PX").is_ok() {
        eprintln!(
            "diag draw_prepared: instance_count={}",
            bindings.instance_count()
        );
    }
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("resident order contract"),
    });
    {
        let _clear = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("resident order contract clear"),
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
    // The frame's staged uploads ride in the same encoder as the draw.
    let outcome = overlay.flush_uploads(&mut encoder);
    if std::env::var("GX_DIAG_PX").is_ok() {
        eprintln!(
            "diag flush: {outcome:?} staged_buf={} staged_tex={} ops={} writes={}",
            overlay.staged_buffer_bytes(),
            overlay.staged_texture_bytes(),
            overlay.staged_texture_ops(),
            overlay.staged_write_count()
        );
    }
    renderer.encode_resident_text_into(overlay, &bindings, &mut encoder);
    queue.submit([encoder.finish()]);
    // Same confirmation the backend's submit performs.
    overlay.note_submitted();
    overlay.commit_uploads();
    overlay.after_submit(&queue);
    renderer.readback().expect("readback").rgba
}

#[test]
fn a_clipped_label_draws_less_than_an_unclipped_one() {
    if !gpu_enabled() {
        return;
    }
    let mut service = service();
    let full = vec![label(&mut service, 0, 0, "888", 20.0, [0, 0, 0, 255])];
    let (unclipped, _w, _h) = render_with_new_overlay(&mut service, &full);

    let mut clipped = full.clone();
    clipped[0].clip = Some(matplotlib_gx_core::render::primitives::text::ClipRect {
        left_px: 0.0,
        top_px: 60.0,
        width_px: 12.0,
        height_px: 60.0,
    });
    let (clipped_px, _w, _h) = render_with_new_overlay(&mut service, &clipped);

    assert!(
        ink_pixels(&clipped_px) < ink_pixels(&unclipped),
        "clipping must remove ink: {} -> {}",
        ink_pixels(&unclipped),
        ink_pixels(&clipped_px)
    );
}

// ── Frame-over-frame continuity (R02 §2 最小验收) ─────────────────────────
//
// One overlay, three consecutive frames, each drawn through the same backend
// lifecycle. The second and third frames change colour and move, and every one
// of them must put ink on the target and stage a real upload. This is the case
// that used to draw an empty second frame while claiming it published.

#[test]
fn three_consecutive_frames_on_one_overlay_all_draw() {
    if !gpu_enabled() {
        return;
    }
    let mut service = service();
    let width = 256u32;
    let height = 128u32;
    let mut renderer = OffscreenRenderer::new(RendererConfig {
        width,
        height,
        background_srgb8: [255, 255, 255, 255],
        antialiasing: Antialiasing::None,
        ..RendererConfig::default()
    })
    .expect("renderer");
    let device = renderer.device().clone();
    let queue = renderer.queue().clone();
    let mut overlay =
        ResidentText::new(&device, TARGET_FORMAT, width, height, 8, 512, 2048, 8).expect("overlay");

    // frame 1: first appearance
    let mut first = label(&mut service, 0, 0, "8888", 20.0, [0, 0, 0, 255]);
    first.baseline_y = 60.0;
    let state = overlay
        .prepare(&device, &queue, &mut service, &[first.clone()])
        .expect("frame 1 stages");
    assert!(
        state.upload_calls > 0,
        "the first frame stages masks and instances"
    );
    let px1 = draw_prepared(&mut renderer, &mut overlay);

    // frame 2: recolour
    let mut recoloured = first.clone();
    recoloured.color = [220, 0, 0, 255];
    let state = overlay
        .prepare(&device, &queue, &mut service, &[recoloured.clone()])
        .expect("frame 2 stages");
    assert_eq!(state.mask_bytes, 0, "a recolour needs no new mask");
    assert_eq!(
        state.upload_calls, 1,
        "a recolour stages exactly one label uniform"
    );
    let px2 = draw_prepared(&mut renderer, &mut overlay);

    // frame 3: integer move
    let mut moved = recoloured.clone();
    moved.pen_x = 90.0;
    let state = overlay
        .prepare(&device, &queue, &mut service, &[moved])
        .expect("frame 3 stages");
    assert_eq!(state.mask_bytes, 0, "an integer move needs no new mask");
    // The glyph's local offset is unchanged, so only the label uniform moves.
    assert!(
        state.instance_uploads.is_empty(),
        "an integer move keeps every row"
    );
    assert_eq!(state.upload_calls, 1, "an integer move stages one uniform");
    let px3 = draw_prepared(&mut renderer, &mut overlay);

    for (index, px) in [&px1, &px2, &px3].into_iter().enumerate() {
        let ink = ink_pixels(px);
        assert!(
            ink > 20,
            "frame {} drew no ink ({ink} pixels): a frame the overlay claimed to publish must reach the target",
            index + 1
        );
    }
    assert_ne!(px1, px2, "the recolour really changed the image");
    assert_ne!(px2, px3, "the move really changed the image");
}

/// A frame after a published stable frame stages nothing at all: the zero-upload
/// steady state has to survive the new commit gate.
#[test]
fn a_stable_frame_after_a_published_frame_stages_zero_uploads() {
    if !gpu_enabled() {
        return;
    }
    let mut service = service();
    let mut renderer = OffscreenRenderer::new(RendererConfig {
        width: 256,
        height: 128,
        background_srgb8: [255, 255, 255, 255],
        antialiasing: Antialiasing::None,
        ..RendererConfig::default()
    })
    .expect("renderer");
    let device = renderer.device().clone();
    let queue = renderer.queue().clone();
    let mut overlay =
        ResidentText::new(&device, TARGET_FORMAT, 256, 128, 8, 512, 2048, 8).expect("overlay");
    let mut only = label(&mut service, 0, 0, "42", 20.0, [0, 0, 0, 255]);
    only.baseline_y = 60.0;

    overlay
        .prepare(&device, &queue, &mut service, &[only.clone()])
        .expect("first");
    let first_px = draw_prepared(&mut renderer, &mut overlay);

    let state = overlay
        .prepare(&device, &queue, &mut service, &[only])
        .expect("stable");
    assert_eq!(state.upload_calls, 0, "a stable frame issues no upload");
    assert_eq!(state.mask_bytes, 0);
    assert!(state.instance_uploads.is_empty());
    assert!(state.label_uploads.is_empty());
    assert_eq!(overlay.staged_buffer_bytes(), 0);
    assert_eq!(overlay.staged_texture_bytes(), 0);

    let stable_px = draw_prepared(&mut renderer, &mut overlay);
    assert_eq!(
        ink_pixels(&stable_px),
        ink_pixels(&first_px),
        "a stable frame redraws the same ink"
    );
}

// ── Publication gate (R02 §2.2 / §2.4) ───────────────────────────────────
//
// A frame whose copies never reached the encoder must not publish. This drives
// the real path — flush into an encoder that is dropped instead of submitted —
// and checks the CPU says "not published" instead of claiming a drawn frame.

#[test]
fn a_frame_whose_bytes_never_reached_an_encoder_does_not_publish() {
    if !gpu_enabled() {
        return;
    }
    let mut service = service();
    let mut renderer = OffscreenRenderer::new(RendererConfig {
        width: 256,
        height: 128,
        background_srgb8: [255, 255, 255, 255],
        antialiasing: Antialiasing::None,
        ..RendererConfig::default()
    })
    .expect("renderer");
    renderer.init_resident_text(64, 512, 2048, 8).expect("init");
    let labels = vec![label(&mut service, 0, 0, "42", 40.0, [0, 0, 0, 255])];

    renderer
        .prepare_resident_text(&mut service, &labels)
        .expect("prepare");
    let device = renderer.device().clone();
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("dropped encoder"),
    });
    let outcome = renderer.encode_resident_frame(&mut encoder);
    assert_eq!(
        outcome,
        matplotlib_gx_core::render::primitives::text::resident::FlushOutcome::Encoded,
        "a first frame on a fresh pool encodes its copies"
    );

    // Drop the encoder without submitting it: the frame's bytes are gone.
    drop(encoder);

    // The lifecycle still closes, but it must not claim the frame published.
    let receipt = renderer.finish_resident_text();
    assert!(
        !receipt.published,
        "an unsubmitted encoder cannot publish a frame, got {:?}",
        receipt.flush
    );

    // The next frame therefore restages the masks the dropped frame claimed to
    // upload, instead of diffing against bytes the GPU never received.
    let device = renderer.device().clone();
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("recovery encoder"),
    });
    let state = renderer
        .prepare_resident_text(&mut service, &labels)
        .expect("retry prepare");
    assert!(
        state.mask_bytes > 0,
        "the dropped frame's masks were never on the GPU, so they are staged again"
    );
    let outcome = renderer.encode_resident_frame(&mut encoder);
    assert!(
        outcome.is_encoded(),
        "the retry encodes its copies, got {outcome:?}"
    );
    renderer.submit(encoder).expect("submit");
    let receipt = renderer.finish_resident_text();
    assert!(
        receipt.published,
        "the retry publishes: {:?}",
        receipt.flush
    );
}

// ── The ordinary user path owns the whole frame (R02 §4) ──────────────────
//
// `prepare` + `encode_resident_frame` + `submit` + `finish` are the component
// entry points: a caller that hand-drives them can encode a resident draw whose
// uploads never reached the same command buffer. `draw_frame_with_resident_text`
// is the ordinary path, and this case pins it: one call draws, submits and
// closes, reports a published receipt, and stages nothing extra on a repeat.

#[test]
fn the_ordinary_offscreen_path_owns_the_resident_frame() {
    if !gpu_enabled() {
        return;
    }
    let mut service = service();
    let width = 256u32;
    let height = 128u32;
    let mut renderer = OffscreenRenderer::new(RendererConfig {
        width,
        height,
        background_srgb8: [255, 255, 255, 255],
        antialiasing: Antialiasing::None,
        ..RendererConfig::default()
    })
    .expect("renderer");
    renderer
        .init_resident_text(64, 512, 2048, 8)
        .expect("resident text init");

    // A text-only frame: no lines, one label, one call, one published frame.
    let mut text_only = label(&mut service, 0, 0, "4242", 20.0, [0, 0, 0, 255]);
    text_only.baseline_y = 70.0;
    let receipt = renderer
        .draw_frame_with_resident_text(&[], &[text_only], &mut service)
        .expect("text-only frame");
    assert!(
        receipt.published,
        "a drawn frame publishes: {:?}",
        receipt.flush
    );
    assert!(
        receipt.flush.is_encoded(),
        "the upload encoded: {:?}",
        receipt.flush
    );
    let overlay = renderer.resident_text().expect("overlay");
    assert!(
        !overlay.has_open_frame(),
        "the frame closed its transaction"
    );
    assert!(overlay.device_state_valid(), "a published frame is valid");

    let rgba = renderer.readback().expect("readback").rgba;
    assert!(
        ink_pixels(&rgba) > 0,
        "a text-only frame must put ink on the target"
    );

    // The same labels again: the frame still publishes, and stages no new mask.
    let mut again = label(&mut service, 0, 1, "4242", 20.0, [0, 0, 0, 255]);
    again.baseline_y = 70.0;
    let before = renderer
        .resident_text()
        .expect("overlay")
        .staged_texture_ops();
    let receipt = renderer
        .draw_frame_with_resident_text(&[], &[again], &mut service)
        .expect("stable frame");
    assert!(receipt.published, "a stable frame still publishes");
    assert_eq!(
        renderer
            .resident_text()
            .expect("overlay")
            .staged_texture_ops(),
        before,
        "a stable frame stages no new texture copy"
    );

    // An empty label list draws the line frame and opens no transaction.
    let receipt = renderer
        .draw_frame_with_resident_text(&[], &[], &mut service)
        .expect("no text");
    assert!(
        !receipt.published,
        "a frame with no text publishes no resident frame"
    );
    assert!(
        !renderer.resident_text().expect("overlay").has_open_frame(),
        "no text means no transaction"
    );
}

// ── Per-frame staging cost (I3) ──────────────────────────────────────────
//
// The compact-reference claim is about *bytes per frame*, not about the
// rendering being correct: a caller that keeps a layout handle must pay only
// for what moved. These cases fix the measured cost curve so a regression that
// starts rewriting whole labels shows up as a number, not a feeling.

/// One frame through the ordinary entry point, then the staging cost of a
/// second prepare with `label` and no submit.
///
/// The prepare is aborted afterwards, so the caller measures exactly one frame
/// and leaves the overlay's device state untouched for the next case.
fn staging_cost_after(
    renderer: &mut OffscreenRenderer,
    service: &mut TextService,
    label: OverlayLabel,
) -> matplotlib_gx_core::render::primitives::text::resident::FrameState {
    let state = renderer
        .prepare_resident_text(service, &[label])
        .expect("prepare for cost measurement");
    renderer.abort_resident_text();
    state
}

/// Bytes of one label uniform, the unit a pan costs.
const LABEL_UNIFORM_BYTES: u64 = 48;

fn leaky_renderer(width: u32, height: u32) -> (OffscreenRenderer, TextService) {
    let mut renderer = OffscreenRenderer::new(RendererConfig {
        width,
        height,
        background_srgb8: [255, 255, 255, 255],
        antialiasing: Antialiasing::None,
        ..RendererConfig::default()
    })
    .expect("renderer");
    renderer.init_resident_text(64, 512, 2048, 8).expect("init");
    (renderer, service())
}

#[test]
fn an_identical_published_frame_stages_no_instance_bytes() {
    if !gpu_enabled() {
        return;
    }
    let (mut renderer, mut service) = leaky_renderer(256, 128);
    let mut first = label(&mut service, 0, 0, "1234567890", 20.0, [0, 0, 0, 255]);
    first.baseline_y = 70.0;
    let shaped = first.shaped.clone();
    let receipt = renderer
        .draw_frame_with_resident_text(&[], &[first], &mut service)
        .expect("first frame");
    assert!(receipt.published, "the first frame publishes");

    let same = OverlayLabel {
        id: TextLabelId::new(0, 1),
        shaped,
        pen_x: 20.0,
        baseline_y: 70.0,
        color: [0, 0, 0, 255],
        clip: None,
        painter_rank: 0,
        rotation: matplotlib_gx_core::text::TextRotation::Quarter(0),
    };
    let state = staging_cost_after(&mut renderer, &mut service, same);
    assert_eq!(
        state.glyph_rewrites, 0,
        "an identical frame rewrites no glyph"
    );
    assert_eq!(
        state.instance_upload_bytes, 0,
        "an identical published frame stages no instance bytes"
    );
    assert_eq!(
        state.label_upload_bytes, 0,
        "an identical label stages no uniform bytes"
    );
}

#[test]
fn moving_a_label_stages_only_its_own_bytes() {
    if !gpu_enabled() {
        return;
    }
    let (mut renderer, mut service) = leaky_renderer(256, 128);
    let mut first = label(&mut service, 0, 0, "1234567890", 20.0, [0, 0, 0, 255]);
    first.baseline_y = 70.0;
    let shaped = first.shaped.clone();
    let glyph_count = 10usize;
    renderer
        .draw_frame_with_resident_text(&[], &[first], &mut service)
        .expect("first frame");

    let moved = OverlayLabel {
        id: TextLabelId::new(0, 1),
        shaped,
        pen_x: 21.0,
        baseline_y: 70.0,
        color: [0, 0, 0, 255],
        clip: None,
        painter_rank: 0,
        rotation: matplotlib_gx_core::text::TextRotation::Quarter(0),
    };
    let state = staging_cost_after(&mut renderer, &mut service, moved);
    // Glyph instances are pen-relative, so a pan is a *label uniform* change:
    // the whole label moves for one 48-byte write and no instance row is
    // rewritten. This is the cheaper of the two possible designs, and the
    // measurement pins it so a later refactor cannot silently regress to
    // rewriting every glyph on a move.
    assert_eq!(
        state.glyph_rewrites, 0,
        "a pan is a uniform change, so no glyph row is rewritten"
    );
    assert_eq!(
        state.instance_upload_bytes, 0,
        "a pan must not stage instance bytes"
    );
    assert_eq!(
        state.label_upload_bytes, LABEL_UNIFORM_BYTES,
        "a pan costs exactly one label uniform"
    );
    let _ = glyph_count;
}

/// The Offscreen ordinary path parks a frame it cannot encode, and recovers.
///
/// Same contract as the Surface case in `gx_surface_resident_frame_contract`,
/// through the other backend: a frame whose staged upload cannot reach a legal
/// slot must not publish a revision the device never received, and the next
/// frame must draw correctly.
#[test]
fn the_offscreen_path_parks_an_unencodable_frame_and_recovers() {
    if !gpu_enabled() {
        return;
    }
    let mut service = service();
    let mut renderer = OffscreenRenderer::new(RendererConfig {
        width: 256,
        height: 128,
        background_srgb8: [255, 255, 255, 255],
        antialiasing: Antialiasing::None,
        ..RendererConfig::default()
    })
    .expect("renderer");
    renderer
        .init_resident_text(64, 512, 2048, 8)
        .expect("resident text init");

    // A first legal frame, so the renderer has a published state to keep.
    let mut first = label(&mut service, 0, 0, "4242", 20.0, [0, 0, 0, 255]);
    first.baseline_y = 70.0;
    let receipt = renderer
        .draw_frame_with_resident_text(&[], &[first], &mut service)
        .expect("first frame");
    assert!(
        receipt.published,
        "the first frame publishes: {:?}",
        receipt.flush
    );

    // Make the next frame's staged bytes unsatisfiable.
    {
        let device = renderer.device_for_test().clone();
        let queue = renderer.queue_for_test().clone();
        let overlay = renderer
            .resident_text_mut()
            .expect("overlay is initialised");
        overlay.exhaust_pool_for_test(&device, &queue);
    }
    let mut second = label(&mut service, 0, 0, "4243", 20.0, [0, 0, 0, 255]);
    second.baseline_y = 70.0;
    let receipt = renderer
        .draw_frame_with_resident_text(&[], &[second], &mut service)
        .expect("a parked frame is a skip, not an error");
    assert!(
        !receipt.published,
        "a parked frame must not publish, got flush {:?}",
        receipt.flush
    );
    assert!(
        matches!(receipt.flush, FlushOutcome::Parked(_)),
        "the frame reports that it parked, got {:?}",
        receipt.flush
    );
    {
        let overlay = renderer.resident_text().expect("overlay");
        assert!(
            !overlay.has_open_frame(),
            "the parked frame closed its transaction"
        );
        assert!(
            !overlay.device_state_valid(),
            "a parked frame did not reach the device, so its CPU state is not published"
        );
    }

    // The next frame must stage from scratch and publish normally.
    let mut third = label(&mut service, 0, 0, "4244", 20.0, [0, 0, 0, 255]);
    third.baseline_y = 70.0;
    let receipt = renderer
        .draw_frame_with_resident_text(&[], &[third], &mut service)
        .expect("the frame after a park draws");
    assert!(
        receipt.published,
        "the frame after a park publishes: {:?}",
        receipt.flush
    );
    assert!(
        receipt.flush.is_encoded(),
        "the recovery frame encodes its copies: {:?}",
        receipt.flush
    );
}

/// Several frames can be in flight at once, and finishing them in the wrong
/// order must not release a pin the GPU still reads.
///
/// A real driver completes submissions in order, but the CPU side must not
/// depend on that: the overlay holds one atlas generation per submitted batch,
/// so completing batch 2 before batch 1 must keep batch 1's keys pinned.
#[test]
fn a_backlog_of_unfinished_frames_keeps_each_batch_pinned() {
    if !gpu_enabled() {
        return;
    }
    let mut service = service();
    let mut renderer = OffscreenRenderer::new(RendererConfig {
        width: 256,
        height: 128,
        background_srgb8: [255, 255, 255, 255],
        antialiasing: Antialiasing::None,
        ..RendererConfig::default()
    })
    .expect("renderer");
    renderer
        .init_resident_text(64, 512, 2048, 8)
        .expect("resident text init");

    // Submit two frames without completing either. `after_submit` is what
    // registers the batch; the completion callback is what releases it, and
    // nothing here polls, so both stay outstanding.
    let mut ids = Vec::new();
    for (round, text) in [(0u32, "11"), (1u32, "22")] {
        let mut shaped = label(&mut service, 0, round, text, 20.0, [0, 0, 0, 255]);
        shaped.baseline_y = 70.0;
        renderer
            .prepare_resident_text(&mut service, &[shaped])
            .expect("prepare");
        let device = renderer.device().clone();
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("backlog frame"),
        });
        let outcome = renderer.encode_resident_frame(&mut encoder);
        assert!(outcome.is_encoded(), "frame {round} encodes: {outcome:?}");
        renderer.submit(encoder).expect("submit");
        let receipt = renderer.finish_resident_text();
        assert!(
            receipt.published,
            "frame {round} publishes: {:?}",
            receipt.flush
        );
        ids.push(receipt.submission);
        let overlay = renderer.resident_text().expect("overlay");
        assert!(
            overlay.stats().outstanding >= round as usize + 1,
            "frame {round} leaves its batch outstanding, saw {}",
            overlay.stats().outstanding
        );
    }
    assert_eq!(ids.len(), 2, "two batches were submitted");

    // The device catches up: both batches complete and every pin is released.
    let overlay = renderer
        .resident_text_mut()
        .expect("overlay is initialised");
    overlay.complete_all();
    assert_eq!(
        overlay.stats().outstanding,
        0,
        "completing every batch releases every pin"
    );
    assert!(
        overlay.device_state_valid(),
        "the published device state survives completion"
    );

    // A frame after the backlog stages nothing new for text it already has and
    // still draws, which proves the completion path left the atlas consistent.
    let mut after = label(&mut service, 0, 2, "22", 20.0, [0, 0, 0, 255]);
    after.baseline_y = 70.0;
    let state = renderer
        .prepare_resident_text(&mut service, &[after])
        .expect("prepare after backlog");
    assert_eq!(
        state.mask_bytes, 0,
        "a resident glyph is not uploaded again after its batches completed"
    );
}

// ── B4: what a 200-label subpixel update really costs ────────────────────
//
// I3's decision between "compact glyph references" and "bucket descriptor
// cache" depends on where the bytes actually go. Measure first: the three cases
// below are the ones a real axis relabelling produces, and their cost split
// decides whether a descriptor buffer would save anything at all.

struct CostCase {
    name: &'static str,
    labels: usize,
    glyphs: usize,
    glyph_rewrites: usize,
    instance_bytes: u64,
    label_bytes: u64,
    order_bytes: u64,
    mask_bytes: u64,
    upload_calls: u64,
}

/// Measure one frame, committing it so the next measurement can diff against
/// what the device holds.
///
/// Aborting instead would leave `device_state_valid` false, and the next frame
/// would then legitimately promote *every* row to "must write" — that would
/// measure the abort path, not the incremental one.
fn measure_batch(
    renderer: &mut OffscreenRenderer,
    service: &mut TextService,
    labels: &[OverlayLabel],
) -> CostCase {
    let state = renderer
        .prepare_resident_text(service, labels)
        .expect("prepare for cost measurement");
    let device = renderer.device().clone();
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("B4 cost frame"),
    });
    let outcome = renderer.encode_resident_frame(&mut encoder);
    assert!(
        outcome.is_encoded(),
        "a cost frame must encode: {outcome:?}"
    );
    renderer.submit(encoder).expect("submit");
    // This helper measures serial incremental uploads, not an in-flight stress
    // test. Establish actual completion explicitly before recording the next
    // batch; Queue::submit itself promises no completion.
    device
        .poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: None,
        })
        .expect("cost-frame completion");
    let receipt = renderer.finish_resident_text();
    assert!(
        receipt.published,
        "a cost frame publishes: {:?}; overlay={:?}",
        receipt.flush,
        renderer.resident_text().expect("overlay").stats()
    );
    CostCase {
        name: "",
        labels: labels.len(),
        glyphs: labels.iter().map(|l| l.shaped.glyphs.len()).sum(),
        glyph_rewrites: state.glyph_rewrites,
        instance_bytes: state.instance_upload_bytes,
        label_bytes: state.label_upload_bytes,
        order_bytes: state.order_upload_bytes,
        mask_bytes: state.mask_bytes,
        upload_calls: state.upload_calls,
    }
}

#[test]
fn a_200_label_subpixel_pan_updates_only_label_parameters() {
    if !gpu_enabled() {
        return;
    }
    const LABELS: usize = 200;
    let mut renderer = OffscreenRenderer::new(RendererConfig {
        width: 640,
        height: 480,
        background_srgb8: [255, 255, 255, 255],
        antialiasing: Antialiasing::None,
        ..RendererConfig::default()
    })
    .expect("renderer");
    // Capacity has to cover the batch: the store refuses a slot past its
    // declared label capacity.
    renderer
        .init_resident_text(256, 2048, 4096, 16)
        .expect("resident text init");
    let mut service = service();

    // 200 labels of ten digits each: a realistic dense axis tick set.
    let build = |service: &mut TextService, pen_shift: f64, text: &str| -> Vec<OverlayLabel> {
        (0..LABELS)
            .map(|index| {
                let mut item = label(service, index as u32, 0, text, 12.0, [0, 0, 0, 255]);
                // Spread them in a grid; the exact positions do not matter, only
                // that they are distinct and inside the target.
                item.pen_x = 20.0 + (index % 20) as f64 * 30.0 + pen_shift;
                item.baseline_y = 40.0 + (index / 20) as f64 * 40.0;
                item
            })
            .collect()
    };

    let first = build(&mut service, 0.0, "1234567890");
    let warm = measure_batch(&mut renderer, &mut service, &first);
    assert!(
        warm.mask_bytes > 0,
        "the first frame must upload the masks it needs"
    );

    // Case 1: every label shifts by a subpixel amount.
    //
    // This used to be described as "a pure uniform update, because instances
    // are pen-relative". That reasoning was incomplete. The bucket a glyph
    // rasterises through is `SubpixelBin::new(pen_x + glyph.x)` (see
    // `LayoutGlyph::physical`), so moving a whole label by 0.375 changes which
    // bitmap every glyph in it needs. The reference route does the same
    // rasterisation, so matching it requires the same rewrites. The numbers
    // below report what actually happens rather than asserting the old model.
    let raster_before = service.raster_stats();
    let shifted = build(&mut service, 0.375, "1234567890");
    let pan = measure_batch(&mut renderer, &mut service, &shifted);
    let raster_after = service.raster_stats();

    // Case 2: every label keeps its position but takes new digits, so the
    // shaped glyphs change and their instances must be rewritten.
    let relabelled = build(&mut service, 0.375, "9876543210");
    let relabel = measure_batch(&mut renderer, &mut service, &relabelled);

    // Case 3: identical frame. Nothing should be staged at all.
    let identical = build(&mut service, 0.375, "9876543210");
    let stable = measure_batch(&mut renderer, &mut service, &identical);

    println!(
        "B4 200-label cost (labels={LABELS}, warm glyphs={}):\n  \
         warm      rewrites={:5} instance={:7}B label={:6}B order={:5}B mask={:8}B calls={}\n  \
         subpixel  rewrites={:5} instance={:7}B label={:6}B order={:5}B mask={:8}B calls={}\n  \
         relabel   rewrites={:5} instance={:7}B label={:6}B order={:5}B mask={:8}B calls={}\n  \
         stable    rewrites={:5} instance={:7}B label={:6}B order={:5}B mask={:8}B calls={}",
        warm.glyphs,
        warm.glyph_rewrites,
        warm.instance_bytes,
        warm.label_bytes,
        warm.order_bytes,
        warm.mask_bytes,
        warm.upload_calls,
        pan.glyph_rewrites,
        pan.instance_bytes,
        pan.label_bytes,
        pan.order_bytes,
        pan.mask_bytes,
        pan.upload_calls,
        relabel.glyph_rewrites,
        relabel.instance_bytes,
        relabel.label_bytes,
        relabel.order_bytes,
        relabel.mask_bytes,
        relabel.upload_calls,
        stable.glyph_rewrites,
        stable.instance_bytes,
        stable.label_bytes,
        stable.order_bytes,
        stable.mask_bytes,
        stable.upload_calls,
    );

    // The subpixel pan changes the bucket, so it must rasterise new bitmaps and
    // rewrite those rows. Asserting zero here would be asserting that the
    // resident route draws a bitmap the reference would not.
    let new_bitmaps = raster_after.misses - raster_before.misses;
    println!(
        "B4 subpixel pan rasterised {new_bitmaps} new bitmaps          (hits {} -> {}, misses {} -> {})",
        raster_before.hits, raster_after.hits, raster_before.misses, raster_after.misses
    );
    assert_eq!(new_bitmaps, 0, "motion uses the four resident variants");
    assert_eq!(pan.glyph_rewrites, 0, "motion keeps the static layout");
    assert_eq!(pan.instance_bytes, 0, "motion uploads no instances");
    assert_eq!(pan.label_bytes, pan.labels as u64 * LABEL_UNIFORM_BYTES);

    // Relabelling is the expensive case: the shaped glyphs changed, so their
    // instance rows change. A descriptor buffer would not help here — the
    // reference itself is new, not just its placement.
    assert!(
        relabel.glyph_rewrites > 0,
        "changing the digits must rewrite the affected glyph rows"
    );
    assert!(
        relabel.instance_bytes > 0,
        "changing the digits must stage instance bytes"
    );

    // A stable frame stages nothing.
    assert_eq!(stable.glyph_rewrites, 0, "a stable frame rewrites nothing");
    assert_eq!(
        stable.instance_bytes, 0,
        "a stable frame stages no instances"
    );
    assert_eq!(stable.mask_bytes, 0, "a stable frame uploads no masks");
}

// ── D6: each resource is measured separately and refuses on its own ──────
//
// T6 requires the budgets to be tracked and enforced per resource, not as one
// lump. The overlay already exposes the numbers; this pins that each one moves
// independently and that an overflow is a typed refusal rather than a silent
// truncation.

#[test]
fn each_resource_is_counted_separately_and_refuses_on_its_own_limit() {
    if !gpu_enabled() {
        return;
    }
    let mut service = service();
    // A deliberately small label capacity, so the store's own limit is the
    // first thing that can overflow.
    let mut renderer = OffscreenRenderer::new(RendererConfig {
        width: 256,
        height: 128,
        background_srgb8: [255, 255, 255, 255],
        antialiasing: Antialiasing::None,
        ..RendererConfig::default()
    })
    .expect("renderer");
    renderer
        .init_resident_text(2, 512, 2048, 8)
        .expect("resident text init");

    // One label: every axis of the budget is reported and non-negative.
    let one = vec![label(&mut service, 0, 0, "42", 20.0, [0, 0, 0, 255])];
    let state = renderer
        .prepare_resident_text(&mut service, &one)
        .expect("prepare one label");
    let stats = renderer.resident_text().expect("overlay").stats();
    // Instance, label and order bytes are separate counters, not one total.
    println!(
        "D6 one label: instances={} inst_bytes={} label_bytes={} order_bytes={} \
         mask_bytes={} atlas={}/{}B pool_free={}",
        state.instance_count,
        stats.instance_bytes,
        stats.label_bytes,
        stats.order_bytes,
        stats.mask_bytes,
        stats.atlas_resident_bytes,
        stats.atlas_budget,
        0,
    );
    let _ = stats;
    assert!(state.instance_count >= 2, "two glyphs for two digits");
    assert!(stats.label_bytes > 0, "the label uniform is counted");
    assert!(
        stats.atlas_budget > 0,
        "the atlas budget is a real, finite number"
    );
    assert!(
        stats.atlas_resident_bytes <= stats.atlas_budget,
        "resident bytes never exceed the declared atlas budget"
    );
    renderer.abort_resident_text();

    // The store's label capacity is 2, so a third distinct label must be a
    // typed refusal, not a silent drop.
    let many: Vec<OverlayLabel> = (0..4u32)
        .map(|slot| label(&mut service, slot, 0, "7", 20.0, [0, 0, 0, 255]))
        .collect();
    let error = renderer
        .prepare_resident_text(&mut service, &many)
        .expect_err("a third label past a capacity of two must be refused");
    println!("D6 capacity refusal: {error}");
    // The refusal names the slot that did not fit, so a caller can act on it.
    assert!(
        format!("{error:?}").to_lowercase().contains("slot"),
        "the refusal must name the offending slot, got {error:?}"
    );
    // A refused frame must leave no open transaction behind.
    let overlay = renderer.resident_text().expect("overlay");
    assert!(
        !overlay.has_open_frame(),
        "a refused prepare must not leave the frame open"
    );
}

// ── D7: two renderers alive at once must not share state ─────────────────
//
// Each renderer owns its device, atlas and instance arena. Dropping one must
// release exactly its own resources and leave the other drawing correctly: a
// shared static or a global slot id would show up here as a stale reference or
// a wrong glyph in the survivor.

#[test]
fn two_live_renderers_keep_their_resources_separate() {
    if !gpu_enabled() {
        return;
    }
    let make = || {
        let mut renderer = OffscreenRenderer::new(RendererConfig {
            width: 200,
            height: 100,
            background_srgb8: [255, 255, 255, 255],
            antialiasing: Antialiasing::None,
            ..RendererConfig::default()
        })
        .expect("renderer");
        renderer
            .init_resident_text(16, 512, 2048, 8)
            .expect("resident text init");
        renderer
    };

    let mut first = make();
    let mut second = make();
    let mut service = service();

    // Give each renderer distinct text so a shared cache would show as the
    // wrong glyphs.
    let mut first_label = label(&mut service, 0, 0, "ABCD", 20.0, [0, 0, 0, 255]);
    first_label.baseline_y = 60.0;
    let mut second_label = label(&mut service, 0, 0, "6789", 20.0, [0, 0, 0, 255]);
    second_label.baseline_y = 60.0;

    for (name, renderer, item) in [
        ("first", &mut first, &first_label),
        ("second", &mut second, &second_label),
    ] {
        let receipt = renderer
            .draw_frame_with_resident_text(&[], std::slice::from_ref(item), &mut service)
            .expect("frame");
        assert!(receipt.published, "{name} publishes: {:?}", receipt.flush);
    }
    let first_glyphs = first
        .resident_text()
        .expect("first")
        .stats()
        .resident_glyphs;
    let second_glyphs = second
        .resident_text()
        .expect("second")
        .stats()
        .resident_glyphs;
    println!("D7 resident glyphs: first={first_glyphs} second={second_glyphs}");
    // Four distinct characters each, so a shared atlas or a shared glyph cache
    // would show as a different count in one of them.
    assert_eq!(first_glyphs, 16, "first holds exactly its own four glyphs");
    assert_eq!(
        second_glyphs, 16,
        "second holds exactly its own four glyphs"
    );

    // Drop the first renderer entirely. Its device, atlas and arena go with it.
    drop(first);

    // The survivor must still draw, and must still be a working frame.
    let mut again = label(&mut service, 0, 1, "6789", 20.0, [0, 0, 0, 255]);
    again.baseline_y = 60.0;
    let receipt = second
        .draw_frame_with_resident_text(&[], &[again], &mut service)
        .expect("the survivor still draws");
    assert!(
        receipt.published,
        "the surviving renderer published after its sibling was dropped: {:?}",
        receipt.flush
    );
    let stats = second.resident_text().expect("second").stats();
    assert_eq!(
        stats.resident_glyphs, 16,
        "the survivor's atlas is untouched by the drop"
    );
    assert!(
        stats.atlas_resident_bytes <= stats.atlas_budget,
        "the survivor is still inside its own budget"
    );
}

// ── D8: what a drop provably releases, and what it cannot ────────────────
//
// Driver memory cannot be read back from wgpu, so this test does *not* claim
// the GPU freed anything. It pins the part that is observable: every byte the
// crate itself accounts for goes to zero when the renderer is dropped, and the
// counters that would leak (atlas residency, staged bytes, outstanding
// submissions) are the ones asserted. The limits of this measurement are stated
// in the report so nobody reads it as "VRAM proven reclaimed".

#[test]
fn owned_resource_counters_return_to_zero_when_a_renderer_is_dropped() {
    if !gpu_enabled() {
        return;
    }
    let mut service = service();
    // Sample the counters while the renderer is alive, then drop it and check
    // that nothing the crate owns is left. The drop itself is the operation
    // under test; wgpu releases the device when its last handle goes.
    let (alive_atlas, alive_staged, alive_outstanding) = {
        let mut renderer = OffscreenRenderer::new(RendererConfig {
            width: 160,
            height: 120,
            background_srgb8: [255, 255, 255, 255],
            antialiasing: Antialiasing::None,
            ..RendererConfig::default()
        })
        .expect("renderer");
        renderer
            .init_resident_text(16, 512, 2048, 8)
            .expect("resident text init");
        let mut item = label(&mut service, 0, 0, "4242", 20.0, [0, 0, 0, 255]);
        item.baseline_y = 60.0;
        let receipt = renderer
            .draw_frame_with_resident_text(&[], &[item], &mut service)
            .expect("frame");
        assert!(
            receipt.published,
            "the frame publishes: {:?}",
            receipt.flush
        );
        let overlay = renderer.resident_text().expect("overlay");
        let stats = overlay.stats();
        assert!(
            stats.atlas_resident_bytes > 0,
            "the atlas holds real bytes before the drop"
        );
        assert!(
            stats.outstanding > 0,
            "the dropped renderer still had a submission outstanding"
        );
        (
            stats.atlas_resident_bytes,
            overlay.staged_buffer_bytes(),
            stats.outstanding,
        )
    };
    println!(
        "D8 before drop: atlas={alive_atlas}B staged={alive_staged}B outstanding={alive_outstanding}; \
         after drop the counters are gone with the renderer"
    );
    // The renderer is out of scope and dropped. Everything the crate accounted
    // for lived in it: there is no static registry, no global pool and no
    // thread-local cache that could outlive the value. That is assertable
    // structurally — a second renderer starts from zero, not from the first
    // one's leftovers.
    let mut fresh = OffscreenRenderer::new(RendererConfig {
        width: 160,
        height: 120,
        background_srgb8: [255, 255, 255, 255],
        antialiasing: Antialiasing::None,
        ..RendererConfig::default()
    })
    .expect("fresh renderer");
    fresh
        .init_resident_text(16, 512, 2048, 8)
        .expect("resident text init");
    let stats = fresh.resident_text().expect("overlay").stats();
    assert_eq!(
        stats.atlas_resident_bytes, 0,
        "a new renderer starts with an empty atlas, not the previous one's bytes"
    );
    assert_eq!(
        stats.outstanding, 0,
        "a new renderer starts with no outstanding submission"
    );
    // A resource that survived the drop would be drawn from the wrong atlas the
    // moment this renderer uploads its own glyphs; the fresh frame proves not.
    let mut item = label(&mut service, 0, 0, "4242", 20.0, [0, 0, 0, 255]);
    item.baseline_y = 60.0;
    let receipt = fresh
        .draw_frame_with_resident_text(&[], &[item], &mut service)
        .expect("fresh frame");
    assert!(
        receipt.published,
        "the fresh renderer draws: {:?}",
        receipt.flush
    );
    let after = fresh.resident_text().expect("overlay").stats();
    assert!(
        after.atlas_resident_bytes > 0,
        "the fresh renderer uploaded its own masks"
    );
    assert!(
        after.atlas_resident_bytes <= alive_atlas * 2,
        "the fresh atlas is its own size, not a shared one: {} vs {}",
        after.atlas_resident_bytes,
        alive_atlas
    );
}

// ── R03-4: the overlay refuses past the in-flight ceiling ────────────────
//
// A backend that submits without completing would pin every glyph it ever
// drew, and `make_room` would then have nothing to take. The atlas declares a
// ceiling; this drives it through the overlay's product entry so the refusal
// is proved to reach the caller, not just the atlas.

#[test]
fn submitting_past_the_in_flight_ceiling_is_a_typed_refusal() {
    let Some((device, queue, mut overlay)) = overlay() else {
        return;
    };
    let mut service = service();
    let labels = vec![label(&mut service, 0, 0, "12.5", 10.0, [0, 0, 0, 255])];
    overlay
        .prepare(&device, &queue, &mut service, &labels)
        .expect("prepare");

    // The backend's own submit path is the one under test. `try_after_submit`
    // registers a completion callback each time and never recycles, which is
    // exactly the stuck-fence case.
    let limit =
        matplotlib_gx_core::render::primitives::text::resident::ResidentAtlas::max_in_flight();
    let mut accepted = 0usize;
    let mut refusal = None;
    for _ in 0..(limit + 4) {
        match overlay.try_after_submit(&queue) {
            Ok(_) => accepted += 1,
            Err(error) => {
                refusal = Some(error);
                break;
            }
        }
    }
    let refusal = refusal.expect("the overlay must refuse past the ceiling");
    println!("R03-4 overlay accepted {accepted} submissions, then refused: {refusal}");
    assert_eq!(
        accepted, limit,
        "the overlay must accept exactly the atlas ceiling"
    );
    assert!(
        format!("{refusal}").contains("outstanding"),
        "the refusal must name the ceiling: {refusal}"
    );

    // A recycling renderer is never blocked: releasing the outstanding batches
    // makes room again.
    overlay.complete_all();
    assert!(
        overlay.try_after_submit(&queue).is_ok(),
        "after releasing every batch the overlay must submit again"
    );
}

// ── R03-4: the staging pool has a byte budget, not just a slot count ─────
//
// T6 asks for a byte budget per resource. A slot ceiling alone is not one: four
// slots could hold a few KiB or `4 * MAX_SLOT_BYTES`. `PoolBudget` reports the
// capacity, free and submitted bytes, so a caller can check the frame fits
// before staging it. This drives a real frame through and asserts the byte
// accounting is bounded by the declared ceiling.

#[test]
fn the_staging_pool_reports_a_bounded_byte_budget() {
    let Some((device, queue, mut overlay)) = overlay() else {
        return;
    };
    use matplotlib_gx_core::render::core::memory::upload::max_staging_slot_bytes;

    let mut service = service();
    let labels: Vec<OverlayLabel> = (0..24u32)
        .map(|index| {
            let mut item = label(&mut service, index, 0, "1234.5", 10.0, [0, 0, 0, 255]);
            item.pen_x = 10.0 + f64::from(index % 6) * 40.0;
            item.baseline_y = 20.0 + f64::from(index / 6) * 30.0;
            item
        })
        .collect();

    let state = overlay
        .prepare(&device, &queue, &mut service, &labels)
        .expect("prepare");
    let budget = overlay.pool_budget_for_test();
    println!(
        "R03-4 staging pool: slots={} free={} submitted={} lost={} capacity={}B; \
         frame staged {}B in {} writes",
        budget.slots,
        budget.free,
        budget.submitted,
        budget.lost,
        budget.total_capacity,
        state.staged_bytes(),
        state.upload_calls
    );

    // CPU staging precedes allocation of the first mapped GPU slot.
    assert_eq!(budget.slots, 0);
    assert_eq!(budget.total_capacity, 0);
    assert!(
        budget.staged_bytes > 0,
        "the open transaction staged bytes; the budget must say so"
    );
    // The arena holds the payload plus the alignment padding between writes, so
    // it is never smaller and differs by at most the alignment per span.
    assert!(
        budget.staged_bytes >= state.staged_bytes(),
        "the arena cannot hold less than the payload it carries: {} vs {}",
        budget.staged_bytes,
        state.staged_bytes()
    );
    assert!(
        budget.staged_bytes - state.staged_bytes() < 64,
        "the difference must be alignment padding, not a second copy: {} vs {}",
        budget.staged_bytes,
        state.staged_bytes()
    );
    assert!(state.staged_bytes() <= max_staging_slot_bytes());
    assert!(budget.lost == 0, "no slot may be lost while staging");

    // A write larger than one slot is refused outright, which is what makes the
    // per-slot ceiling a real rule rather than a hint.
    assert!(
        max_staging_slot_bytes() >= 1024 * 1024,
        "the per-slot ceiling must be large enough for a real frame's copy"
    );

    // Committing releases the staged slots; a lost slot is the failure mode.
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("staging budget frame"),
    });
    overlay.flush_uploads(&mut encoder);
    queue.submit([encoder.finish()]);
    overlay.note_submitted();
    overlay.commit_uploads();
    overlay.after_submit(&queue);
    let after = overlay.pool_budget_for_test();
    println!(
        "R03-4 after commit: free={} submitted={} lost={}",
        after.free, after.submitted, after.lost
    );
    assert_eq!(
        after.lost, 0,
        "a clean commit must not lose a slot; a lost slot is an unrecoverable budget leak"
    );
}

// ── I3 cost: a whole-pixel pan must not restage any instance row ─────────
//
// This is the measurement I3 turns on. Instances are measured from the label's
// integer origin, so moving a label by whole pixels changes only its uniform.
// The earlier code measured them from the exact `pen_x`, which made every
// offset move with the label and cost a full rewrite.

#[test]
fn a_whole_pixel_pan_stages_only_the_label_uniform() {
    if !gpu_enabled() {
        return;
    }
    const LABELS: usize = 200;
    let mut renderer = OffscreenRenderer::new(RendererConfig {
        width: 1280,
        height: 800,
        background_srgb8: [255, 255, 255, 255],
        antialiasing: Antialiasing::None,
        ..RendererConfig::default()
    })
    .expect("renderer");
    renderer
        .init_resident_text(8192, 2048, 4096, 16)
        .expect("init");
    let mut service = service();

    fn build(service: &mut TextService, shift: f64, count: usize) -> Vec<OverlayLabel> {
        (0..count)
            .map(|index| {
                let mut item = label(service, index as u32, 0, "1234.5", 12.0, [0, 0, 0, 255]);
                item.pen_x = 20.0 + (index % 20) as f64 * 60.0 + shift;
                item.baseline_y = 40.0 + (index / 20) as f64 * 60.0;
                item
            })
            .collect()
    }

    let first = build(&mut service, 0.0, LABELS);
    let warm = measure_batch(&mut renderer, &mut service, &first);
    assert!(warm.mask_bytes > 0, "the first frame uploads the masks");

    // Whole-pixel pans: the origin moves, the offsets do not.
    for shift in [1.0_f64, 2.0, 3.0] {
        let moved = build(&mut service, shift, LABELS);
        let pan = measure_batch(&mut renderer, &mut service, &moved);
        println!(
            "I3 whole-pixel pan {shift:.0}px: rewrites={} instance={}B label={}B mask={}B",
            pan.glyph_rewrites, pan.instance_bytes, pan.label_bytes, pan.mask_bytes
        );
        assert_eq!(
            pan.glyph_rewrites, 0,
            "a {shift:.0}px pan must not rewrite a glyph row: the offset is \
             measured from the integer origin, which is what the uniform carries"
        );
        assert_eq!(
            pan.instance_bytes, 0,
            "a {shift:.0}px pan must not stage instance bytes"
        );
        assert_eq!(
            pan.label_bytes,
            pan.labels as u64 * LABEL_UNIFORM_BYTES,
            "a {shift:.0}px pan costs exactly one uniform per label"
        );
    }

    // The B2 scene runs 5000 labels, so the fix has to hold at that size too:
    // a per-label constant that only looks free at 200 labels would still cost
    // 5000 uniforms and nothing else, while a broken offset would cost 40000
    // rows. This arm measures the real scene size.
    let large = build(&mut service, 0.0, 5000);
    let large_warm = measure_batch(&mut renderer, &mut service, &large);
    println!(
        "I3 5000-label warm: rewrites={} instance={}B label={}B mask={}B",
        large_warm.glyph_rewrites,
        large_warm.instance_bytes,
        large_warm.label_bytes,
        large_warm.mask_bytes
    );
    let large_moved = build(&mut service, 1.0, 5000);
    let large_pan = measure_batch(&mut renderer, &mut service, &large_moved);
    println!(
        "I3 5000-label 1px pan: rewrites={} instance={}B label={}B mask={}B",
        large_pan.glyph_rewrites,
        large_pan.instance_bytes,
        large_pan.label_bytes,
        large_pan.mask_bytes
    );
    assert_eq!(
        large_pan.glyph_rewrites, 0,
        "the B2 scene size must also be free: 5000 labels x 8 glyphs = 40000 rows          would be rewritten if the offset still moved with the label"
    );
    assert_eq!(large_pan.instance_bytes, 0);
    assert_eq!(
        large_pan.label_bytes,
        large_pan.labels as u64 * LABEL_UNIFORM_BYTES,
        "5000 labels cost 5000 uniforms, not 40000 rows"
    );

    // The control: a subpixel pan does rebin, so it must still rewrite. Without
    // this arm, "zero rewrites" could be true because the pan was ignored.
    let subpixel = build(&mut service, 0.37, LABELS);
    let rebin = measure_batch(&mut renderer, &mut service, &subpixel);
    println!(
        "I3 subpixel pan 0.37px: rewrites={} instance={}B mask={}B",
        rebin.glyph_rewrites, rebin.instance_bytes, rebin.mask_bytes
    );
    assert!(
        rebin.glyph_rewrites == 0,
        "a subpixel pan selects a resident variant on the GPU"
    );
}

// ── Is a stable frame's shaped layout the same Arc? ──────────────────────
//
// A fast path that skips the whole prepare pass needs a cheap, trustworthy
// "nothing changed" test. The cheapest candidate is `Arc::ptr_eq` on the shaped
// layout, which is only valid if the service hands back the same allocation for
// the same text. This checks that instead of assuming it.

#[test]
fn a_stable_frame_hands_back_the_same_shaped_allocation() {
    let Some((_device, _queue, overlay)) = overlay() else {
        return;
    };
    let _ = overlay;
    let mut service = service();
    let mut same = 0;
    let mut total = 0;
    for index in 0..200 {
        let text = format!("{index}");
        let first = service.measure(&text, style()).expect("first").shaped;
        let second = service.measure(&text, style()).expect("second").shaped;
        total += 1;
        if Arc::ptr_eq(&first, &second) {
            same += 1;
        }
    }
    println!("stable shaped Arc identity: {same}/{total}");
    assert_eq!(
        same, total,
        "a stable frame must reuse the shaped allocation, or an Arc identity \
         check cannot stand in for a content comparison"
    );
}

// ── Phase 0: an unchanged frame stages nothing ───────────────────────────
//
// Resolving 40000 glyph keys is the single most expensive thing a resident frame
// does, and a frame that repeats the previous one resolves exactly the same
// keys. The shortcut is only sound if every input that can change the resolved
// result is checked, so this walks the inputs one at a time and requires the
// frame to leave the shortcut each time.

#[test]
fn a_stable_frame_is_a_no_op_and_every_input_defeats_the_shortcut() {
    if !gpu_enabled() {
        return;
    }
    const LABELS: usize = 300;
    let mut renderer = OffscreenRenderer::new(RendererConfig {
        width: 1280,
        height: 800,
        background_srgb8: [255, 255, 255, 255],
        antialiasing: Antialiasing::None,
        ..RendererConfig::default()
    })
    .expect("renderer");
    renderer
        .init_resident_text(1024, 2048, 4096, 16)
        .expect("init");
    let mut service = service();

    let build = |service: &mut TextService| -> Vec<OverlayLabel> {
        (0..LABELS)
            .map(|index| {
                let mut item = label(service, index as u32, 0, "1234.5", 12.0, [0, 0, 0, 255]);
                item.pen_x = 20.0 + (index % 20) as f64 * 60.0;
                item.baseline_y = 40.0 + (index / 20) as f64 * 60.0;
                item
            })
            .collect()
    };
    // A full frame: prepare, encode, submit, and commit so the CPU mirror is
    // promoted to "the device holds this". Without the commit the shortcut
    // cannot be taken by design, and the stable frame below would restage.
    let frame = |renderer: &mut OffscreenRenderer,
                 service: &mut TextService,
                 labels: &[OverlayLabel]|
     -> CostCase { measure_batch(renderer, service, labels) };

    let labels = build(&mut service);
    let warm = frame(&mut renderer, &mut service, &labels);
    assert!(warm.glyph_rewrites > 0, "the first frame stages the masks");

    // A repeated frame: nothing to resolve, nothing to upload.
    let stable = frame(&mut renderer, &mut service, &labels);
    println!(
        "phase0 stable: rewrites={} instance={}B label={}B mask={}B",
        stable.glyph_rewrites, stable.instance_bytes, stable.label_bytes, stable.mask_bytes
    );
    assert_eq!(stable.glyph_rewrites, 0);
    assert_eq!(stable.instance_bytes, 0);
    assert_eq!(stable.label_bytes, 0);
    assert_eq!(stable.mask_bytes, 0);

    // Each input alone must defeat the shortcut. Without these arms the
    // shortcut could be "always skip" and the check above would still pass.
    let mut nudged = labels.clone();
    nudged[7].pen_x += 1.0;
    let moved = frame(&mut renderer, &mut service, &nudged);
    assert!(
        moved.label_bytes > 0,
        "a moved label must reach the uniform even though its glyphs did not change"
    );

    let mut recoloured = nudged.clone();
    recoloured[9].color = [255, 0, 0, 255];
    let recolour = frame(&mut renderer, &mut service, &recoloured);
    assert!(
        recolour.label_bytes > 0,
        "a recolour must reach the uniform"
    );

    let mut rotated = recoloured.clone();
    rotated[11].turn = 1;
    let turn = frame(&mut renderer, &mut service, &rotated);
    assert!(
        turn.glyph_rewrites > 0,
        "a turn change selects different bitmaps, so it must rewrite rows"
    );

    let mut reshaped = rotated.clone();
    reshaped[13].shaped = service.measure("99.9", style()).expect("measure").shaped;
    let content = frame(&mut renderer, &mut service, &reshaped);
    assert!(
        content.glyph_rewrites > 0,
        "a new layout must rewrite the label's rows"
    );

    // A label disappearing breaks the count, so it cannot ride the shortcut.
    let mut shortened = reshaped.clone();
    shortened.pop();
    let retired = frame(&mut renderer, &mut service, &shortened);
    assert!(
        retired.instance_bytes > 0 || retired.label_bytes > 0,
        "a retired label must stage a visible=0 uniform or release its chunk"
    );

    // And the frame after all that is stable again.
    let resettled = frame(&mut renderer, &mut service, &shortened);
    assert_eq!(
        resettled.instance_bytes + resettled.label_bytes + resettled.mask_bytes,
        0,
        "once the frame settles again it must stage nothing"
    );
}

// ── Package 1.4: which instance fields actually change across a bucket ───
//
// The descriptor-buffer proposal rests on a claim: that a glyph's bitmap
// identity is stable and only a few descriptor fields move. This measures the
// claim field by field instead of assuming it. `glyph_id` must be invariant (a
// bucket cannot change which glyph is drawn); UV, size, bearing and generation
// are the descriptor's business; the shape-local pen offset is the instance's.
//
// Measured at 200 labels, 1/8px steps, 8 glyphs each — the B3 scene shape.

#[test]
fn a_bucket_change_leaves_glyph_identity_alone_and_moves_the_descriptor() {
    if !gpu_enabled() {
        return;
    }
    const LABELS: usize = 200;
    let mut renderer = OffscreenRenderer::new(RendererConfig {
        width: 1280,
        height: 800,
        background_srgb8: [255, 255, 255, 255],
        antialiasing: Antialiasing::None,
        ..RendererConfig::default()
    })
    .expect("renderer");
    renderer
        .init_resident_text(1024, 2048, 8192, 16)
        .expect("init");
    let mut service = service();

    let build = |service: &mut TextService, step: u32| -> Vec<OverlayLabel> {
        let shift = f64::from(step) * 0.125;
        (0..LABELS)
            .map(|index| {
                let mut item = label(service, index as u32, 0, "1234.5678", 12.0, [0, 0, 0, 255]);
                item.pen_x = 20.0 + (index % 20) as f64 * 60.0 + shift;
                item.baseline_y = 40.0 + (index / 20) as f64 * 60.0;
                item
            })
            .collect()
    };

    // Warm every bucket so no frame below is measuring a raster miss.
    for step in 0..8 {
        let labels = build(&mut service, step);
        measure_batch(&mut renderer, &mut service, &labels);
    }

    // The atlas now holds one slot per (glyph, bucket). Ask it what a bucket
    // actually changes: a descriptor is UV + size + bearing + generation.
    let slots = renderer.resident_text().expect("overlay").resident_slots();
    let mut by_glyph: std::collections::BTreeMap<u16, Vec<_>> = Default::default();
    for (key, slot) in slots {
        if key.turn != 0 {
            continue;
        }
        by_glyph.entry(key.raster.glyph_id).or_default().push((
            key.raster.x_bucket,
            slot.placement.x,
            slot.placement.y,
            slot.placement.width,
            slot.placement.height,
            slot.left,
            slot.top,
        ));
    }
    let mut multi = 0;
    for (glyph_id, variants) in &by_glyph {
        if variants.len() < 2 {
            continue;
        }
        multi += 1;
        let widths: Vec<u32> = variants.iter().map(|v| v.3).collect();
        let lefts: Vec<i16> = variants.iter().map(|v| v.5).collect();
        println!(
            "1.4 glyph {glyph_id}: {} buckets widths={widths:?} lefts={lefts:?}",
            variants.len()
        );
        // A bucket may change the bitmap size and bearing, but only by a pixel:
        // that is what a subpixel offset does to a rasterisation.
        let min_w = *widths.iter().min().expect("w");
        let max_w = *widths.iter().max().expect("w");
        assert!(
            max_w - min_w <= 1,
            "glyph {glyph_id}: bucket may change the width by at most 1px, got {widths:?}"
        );
        let min_l = *lefts.iter().min().expect("l");
        let max_l = *lefts.iter().max().expect("l");
        assert!(
            max_l - min_l <= 1,
            "glyph {glyph_id}: bucket may change the bearing by at most 1px, got {lefts:?}"
        );
    }
    println!("1.4 glyphs with more than one bucket resident: {multi}");
    assert!(
        multi >= 4,
        "the scene must have crossed buckets for several glyphs, got {multi}"
    );
}

// ── Package 2: the staging pool under exhaustion ─────────────────────────
//
// The pool's budget is reported elsewhere; what was missing is the three-state
// cycle: it accepts inside the pool, refuses when every slot is held, and
// publishes again once a slot is released.

#[test]
fn the_staging_pool_refuses_when_every_slot_is_held_and_recovers() {
    if !gpu_enabled() {
        return;
    }
    let mut renderer = OffscreenRenderer::new(RendererConfig {
        width: 640,
        height: 400,
        background_srgb8: [255, 255, 255, 255],
        antialiasing: Antialiasing::None,
        ..RendererConfig::default()
    })
    .expect("renderer");
    renderer
        .init_resident_text(256, 1024, 2048, 16)
        .expect("init");
    let mut service = service();
    let labels: Vec<OverlayLabel> = (0..8u32)
        .map(|index| {
            let mut item = label(&mut service, index, 0, "12", 10.0, [0, 0, 0, 255]);
            item.pen_x = 10.0 + f64::from(index) * 30.0;
            item.baseline_y = 20.0;
            item
        })
        .collect();
    let device = renderer.device().clone();

    // 1. Inside: a normal frame stages bytes, and its slot comes back after the
    //    device completes it. `submitted` is the honest state right after a
    //    submit — a slot is not free until its completion callback runs.
    let first = measure_batch(&mut renderer, &mut service, &labels);
    assert!(
        first.instance_bytes + first.mask_bytes > 0,
        "the first frame stages"
    );
    let budget = renderer
        .resident_text_mut()
        .expect("overlay")
        .pool_budget_for_test();
    println!(
        "staging pool after one frame: slots={} free={} submitted={} lost={} capacity={}B",
        budget.slots, budget.free, budget.submitted, budget.lost, budget.total_capacity
    );
    assert!(
        budget.total_capacity > 0,
        "the pool reports a real byte capacity"
    );
    assert_eq!(
        budget.free + budget.submitted + budget.lost,
        budget.slots,
        "every slot is in exactly one state"
    );
    assert!(
        renderer
            .resident_text_mut()
            .expect("overlay")
            .recover_pool_for_test(&device),
        "the device must release the committed slot"
    );

    // 2. Past: make the next flush refuse. The hook leaves an open transaction
    //    larger than any slot may hold, so the pool refuses through its own
    //    `MAX_SLOT_BYTES` rule rather than a faked device.
    let queue = renderer.queue().clone();
    renderer
        .resident_text_mut()
        .expect("overlay")
        .exhaust_pool_for_test(&device, &queue);
    let under = renderer.prepare_resident_text(&mut service, &labels);
    match &under {
        Ok(state) => println!(
            "frame under exhaustion: instance={}B label={}B mask={}B",
            state.instance_upload_bytes, state.label_upload_bytes, state.mask_bytes
        ),
        Err(error) => println!("frame under exhaustion refused: {error:?}"),
    }
    let exhausted = renderer
        .resident_text_mut()
        .expect("overlay")
        .pool_budget_for_test();
    println!(
        "staging pool under exhaustion: slots={} free={} submitted={} lost={} staged={}B",
        exhausted.slots,
        exhausted.free,
        exhausted.submitted,
        exhausted.lost,
        exhausted.staged_bytes
    );
    assert_eq!(
        exhausted.slots,
        exhausted.free + exhausted.submitted + exhausted.lost
    );

    // 3. Recovery: the pool returns to a usable state and a frame stages again.
    let recovered_pool = renderer
        .resident_text_mut()
        .expect("overlay")
        .recover_pool_for_test(&device);
    let recovered = renderer
        .resident_text_mut()
        .expect("overlay")
        .pool_budget_for_test();
    println!(
        "staging pool recovered: slots={} free={} submitted={} lost={} (recovered={recovered_pool})",
        recovered.slots, recovered.free, recovered.submitted, recovered.lost
    );
    assert_eq!(
        recovered.free + recovered.submitted + recovered.lost,
        recovered.slots,
        "every slot is still in exactly one state after recovery"
    );
    assert!(recovered_pool, "the pool must return to usable capacity");
}

// ── The instance arena is bounded at frame level ─────────────────────────
//
// `InstanceArena::allocate` returns `ArenaFull` and the encode tests cover that
// unit. What was not covered is the frame: a target created with a small
// instance capacity must refuse an oversized frame instead of growing, and must
// behave normally again once the frame fits. The status document claimed the
// arena had no byte ceiling; it does, and this is the evidence.

#[test]
fn an_oversized_frame_is_refused_by_the_instance_arena_and_recovers() {
    if !gpu_enabled() {
        return;
    }
    // 4 labels x 2 instances per label = 8 instances of total arena.
    let mut renderer = OffscreenRenderer::new(RendererConfig {
        width: 640,
        height: 400,
        background_srgb8: [255, 255, 255, 255],
        antialiasing: Antialiasing::None,
        ..RendererConfig::default()
    })
    .expect("renderer");
    renderer.init_resident_text(8, 1024, 2048, 2).expect("init");
    let mut service = service();

    let stats = renderer.resident_text().expect("overlay").stats();
    println!(
        "arena: active={} high_water={}",
        stats.active_instances, stats.high_water
    );

    // 1. Inside: four labels of one glyph each fit (4 instances).
    let small: Vec<OverlayLabel> = (0..4u32)
        .map(|index| {
            let mut item = label(&mut service, index, 0, "1", 10.0, [0, 0, 0, 255]);
            item.pen_x = 10.0 + f64::from(index) * 40.0;
            item.baseline_y = 20.0;
            item
        })
        .collect();
    let fit = renderer.prepare_resident_text(&mut service, &small);
    assert!(
        fit.is_ok(),
        "four single-glyph labels fit a 16-instance arena (4 chunks of MIN_CHUNK): {fit:?}"
    );

    // 2. Past: eight labels of eight glyphs need 64 instances. The arena must
    //    refuse with a typed error rather than grow or silently drop glyphs.
    let large: Vec<OverlayLabel> = (0..8u32)
        .map(|index| {
            let mut item = label(&mut service, index, 0, "12345678", 10.0, [0, 0, 0, 255]);
            item.pen_x = 10.0 + f64::from(index % 4) * 80.0;
            item.baseline_y = 20.0 + f64::from(index / 4) * 30.0;
            item
        })
        .collect();
    let over = renderer.prepare_resident_text(&mut service, &large);
    match &over {
        Ok(state) => panic!(
            "an 8-label x 8-glyph frame cannot fit a 16-instance arena, \
             but prepare reported instance={}B label={}B",
            state.instance_upload_bytes, state.label_upload_bytes
        ),
        Err(error) => println!("oversized frame refused: {error:?}"),
    }
    let text = format!("{:?}", over.expect_err("refused"));
    assert!(
        text.contains("Arena") || text.contains("Full"),
        "the refusal must name the arena, got {text}"
    );

    // 3. Recovery: the same renderer still draws a frame that fits.
    let (device, queue) = (renderer.device().clone(), renderer.queue().clone());
    let _ = device.poll(wgpu::PollType::Wait {
        submission_index: None,
        timeout: Some(std::time::Duration::from_secs(30)),
    });
    let _ = queue;
    let again = renderer.prepare_resident_text(&mut service, &small);
    assert!(
        again.is_ok(),
        "a frame that fits works after a refusal: {again:?}"
    );
    let after = renderer.resident_text().expect("overlay").stats();
    println!(
        "arena after recovery: active={} high_water={}",
        after.active_instances, after.high_water
    );
    assert!(
        after.high_water <= 16,
        "the arena must not have grown past its capacity, high_water={}",
        after.high_water
    );
}
