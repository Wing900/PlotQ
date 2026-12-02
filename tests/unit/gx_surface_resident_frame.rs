//! Resident-text frame orchestration on the window surface (R02 §4).
//!
//! The offscreen renderer has a resident entry point that prepares, encodes and
//! finishes a frame itself. The surface renderer acquires its texture inside the
//! draw call, so its transaction has to be opened after acquisition, encoded into
//! the acquired view, and closed only once that view reached the queue.
//!
//! These cases drive [`SurfaceRenderer::draw_frame_with_resident_text`] through a
//! hidden window and assert the observable consequences of that lifecycle:
//!
//! - a text-only frame publishes,
//! - a text-and-line frame publishes both primitives in one submission,
//! - consecutive frames publish and settle,
//! - an empty label list stages nothing, because no transaction opens,
//! - a skipped frame publishes nothing and leaves no open transaction,
//! - a frame that fails before submit aborts instead of publishing.
//!
//! Without `GX_GPU_TESTS=1` the case prints `gx-gpu-tests=off` and returns; the
//! acceptance gate then records NOT_RUN rather than PASS.

#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::sync::Arc;

use matplotlib_gx_core::model::{Line2D, LineData, LineId, LineStyle};
use matplotlib_gx_core::render::core::memory::upload::FlushOutcome;
use matplotlib_gx_core::render::primitives::text::TextLabelId;
use matplotlib_gx_core::render::primitives::text::resident::OverlayLabel;
use matplotlib_gx_core::render::{
    PresentOutcome, RendererConfig, SurfaceAcquire, SurfaceRenderer,
    primitives::stroke::{LineAppearance, LineRenderRequest, LineView},
};
use matplotlib_gx_core::text::{TextLimits, TextService, TextStyle, TextWrap};
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::platform::pump_events::EventLoopExtPumpEvents;
use winit::platform::windows::EventLoopBuilderExtWindows;
use winit::window::{Window, WindowId};

#[path = "../fixtures/gx-t1-text/manifest.rs"]
#[allow(dead_code)]
mod manifest;

#[path = "gx_surface_text_acceptance.rs"]
mod visible_acceptance;

const WIDTH: u32 = 320;
const HEIGHT: u32 = 240;
const DPI: f64 = 100.0;

fn gpu_enabled() -> bool {
    std::env::var("GX_GPU_TESTS").is_ok_and(|value| value == "1")
}

fn style() -> TextStyle {
    TextStyle {
        font_size_pt: 10.0,
        dpi: DPI,
        weight: 400,
        italic: false,
        wrap: TextWrap::None,
    }
}

fn service() -> TextService {
    TextService::new(&manifest::latin_and_han(), TextLimits::default()).expect("fixture fonts")
}

fn label(
    service: &mut TextService,
    slot: u32,
    generation: u32,
    text: &str,
    pen_x: f64,
    baseline_y: f64,
    color: [u8; 4],
) -> OverlayLabel {
    let shaped = service.measure(text, style()).expect("measure").shaped;
    OverlayLabel {
        id: TextLabelId::new(slot, generation),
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

fn line() -> Line2D {
    Line2D::new(
        LineId::new(1),
        LineData::from_points(vec![[0.0, 0.0], [100.0, 100.0]]),
        LineStyle {
            color: [0.1, 0.3, 0.8, 1.0],
            width_points: 1.0,
            visible: true,
        },
    )
    .expect("line")
}

fn request(line: &Line2D) -> LineRenderRequest<'_> {
    LineRenderRequest {
        line,
        view: LineView::from_ranges(
            [0.0, WIDTH as f64],
            [0.0, HEIGHT as f64],
            [WIDTH as f64, HEIGHT as f64],
            DPI,
        )
        .expect("view matches the target"),
        appearance: LineAppearance::default(),
        dash: None,
    }
}

type Body = Box<dyn FnOnce(&mut SurfaceRenderer<'static>)>;

/// Host that creates the hidden window and its renderer on `resumed`.
struct Host {
    bodies: Vec<Body>,
    window: Option<Arc<Window>>,
    renderer: Option<SurfaceRenderer<'static>>,
}

impl ApplicationHandler for Host {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.renderer.is_some() {
            return;
        }
        let window = Arc::new(
            event_loop
                .create_window(
                    Window::default_attributes()
                        .with_visible(false)
                        .with_inner_size(winit::dpi::PhysicalSize::new(WIDTH, HEIGHT)),
                )
                .expect("hidden window"),
        );
        let renderer =
            SurfaceRenderer::new(window.clone(), RendererConfig::new(WIDTH, HEIGHT, [255; 4]))
                .expect("surface renderer");
        self.window = Some(window);
        self.renderer = Some(renderer);
    }

    fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, _: WindowEvent) {}
}

fn drive(event_loop: &mut EventLoop<()>, bodies: Vec<Body>) {
    let mut host = Host {
        bodies,
        window: None,
        renderer: None,
    };
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(120);
    let _ = event_loop.pump_app_events(Some(std::time::Duration::from_millis(50)), &mut host);
    while host.window.is_some() && !host.bodies.is_empty() {
        assert!(
            std::time::Instant::now() < deadline,
            "the surface frame loop did not finish within 120 s"
        );
        if let (Some(renderer), false) = (host.renderer.as_mut(), host.bodies.is_empty()) {
            let body = host.bodies.remove(0);
            body(renderer);
        }
        let _ = event_loop.pump_app_events(Some(std::time::Duration::from_millis(10)), &mut host);
    }
    assert!(host.bodies.is_empty(), "every case body must have run");
}

/// One frame that draws exactly the given labels and no lines.
fn draw_text_frame(
    renderer: &mut SurfaceRenderer<'static>,
    labels: Vec<OverlayLabel>,
    service: &mut TextService,
) -> PresentOutcome {
    renderer
        .draw_frame_with_resident_text(&[], labels, service)
        .expect("a text frame must not error")
}

/// An open transaction after a finished frame would leak staged bytes into the
/// next frame and make `commit_uploads` clear keys the device never received.
fn assert_no_open_transaction(renderer: &SurfaceRenderer<'static>, case: &str) {
    let overlay = renderer.resident_text().expect("overlay is initialised");
    assert!(
        !overlay.has_open_frame(),
        "{case}: the frame closed its upload transaction"
    );
}

/// Everything this target asserts about one published text frame.
fn assert_published(renderer: &SurfaceRenderer<'static>, case: &str) {
    let receipt = renderer
        .last_resident_receipt()
        .unwrap_or_else(|| panic!("{case}: a drawn frame leaves a receipt"));
    assert!(
        receipt.published,
        "{case}: a submitted frame publishes, got flush {:?}",
        receipt.flush
    );
    assert!(
        receipt.flush.is_encoded(),
        "{case}: the flush reached the encoder, got {:?}",
        receipt.flush
    );
    let overlay = renderer.resident_text().expect("overlay is initialised");
    assert!(
        overlay.device_state_valid(),
        "{case}: a submitted frame publishes the overlay's device state"
    );
    assert_no_open_transaction(renderer, case);
}

#[test]
fn surface_resident_frames_follow_the_line_lifecycle() {
    if !gpu_enabled() {
        eprintln!("gx-gpu-tests=off: surface resident frames need a device");
        return;
    }
    let mut bodies: Vec<Body> = Vec::new();

    // 1. A text-only frame: no lines, one label, and the frame still publishes.
    bodies.push(Box::new(|renderer| {
        let mut service = service();
        let labels = vec![label(&mut service, 0, 1, "hi", 20.0, 60.0, [0, 0, 0, 255])];
        assert!(renderer.resident_text().is_none());
        let error = renderer
            .draw_frame_with_resident_text(&[], labels.clone(), &mut service)
            .expect_err("uninitialised text must not be silently discarded");
        assert!(error.to_string().contains("resident text overlay is not initialised"));
        assert!(renderer.last_resident_receipt().is_none());
        renderer.init_resident_text(64, 512, 2048, 8).expect("resident overlay");
        assert_eq!(
            draw_text_frame(renderer, labels, &mut service),
            PresentOutcome::Submitted,
            "a text-only frame is a submitted frame"
        );
        assert_published(renderer, "text-only frame");
    }));

    // 2. Text and lines in one frame: both primitives encode into one
    //    submission, and the line pass is not the only thing that drew.
    bodies.push(Box::new(|renderer| {
        let mut service = service();
        let labels = vec![label(&mut service, 1, 1, "mix", 20.0, 80.0, [0, 0, 0, 255])];
        let line = line();
        let requests = [request(&line)];
        let outcome = renderer
            .draw_frame_with_resident_text(&requests, labels, &mut service)
            .expect("a mixed frame must not error");
        assert_eq!(outcome, PresentOutcome::Submitted);
        assert!(
            renderer.last_frame_stats().is_some(),
            "the line pass still reports its encoded draws"
        );
        assert_published(renderer, "mixed frame");
    }));

    // 3. Consecutive frames: the second moves the label, so it stages an
    //    upload, publishes, and leaves nothing open for the third.
    bodies.push(Box::new(|renderer| {
        let mut service = service();
        let first = vec![label(&mut service, 2, 1, "steady", 20.0, 100.0, [10, 10, 10, 255])];
        assert_eq!(
            draw_text_frame(renderer, first, &mut service),
            PresentOutcome::Submitted
        );
        assert_published(renderer, "first consecutive frame");

        let second = vec![label(&mut service, 2, 2, "moved", 80.0, 140.0, [200, 10, 10, 255])];
        assert_eq!(
            draw_text_frame(renderer, second, &mut service),
            PresentOutcome::Submitted
        );
        assert_published(renderer, "second consecutive frame");

        let third = vec![label(&mut service, 2, 3, "moved", 80.0, 140.0, [200, 10, 10, 255])];
        assert_eq!(
            draw_text_frame(renderer, third, &mut service),
            PresentOutcome::Submitted
        );
        assert_published(renderer, "third consecutive frame");
    }));

    // 4. An empty label list opens no transaction and stages no upload.
    bodies.push(Box::new(|renderer| {
        let mut service = service();
        // Publish something first, so "no upload" is a real comparison and not
        // the trivial "nothing has ever been staged" case.
        let seeded = vec![label(&mut service, 3, 1, "seed", 20.0, 60.0, [0, 0, 0, 255])];
        assert_eq!(
            draw_text_frame(renderer, seeded, &mut service),
            PresentOutcome::Submitted
        );
        let staged_before = renderer
            .resident_text()
            .expect("overlay")
            .staged_write_count();
        assert_eq!(
            draw_text_frame(renderer, Vec::new(), &mut service),
            PresentOutcome::Submitted,
            "a frame with no text still draws its lines and presents"
        );
        let overlay = renderer.resident_text().expect("overlay");
        assert!(
            !overlay.has_open_frame(),
            "an empty label list must not open a transaction"
        );
        assert_eq!(
            overlay.staged_write_count(),
            staged_before,
            "an empty label list must stage no upload"
        );
    }));

    // 5. A skipped frame: nothing encodes, nothing publishes, and the next
    //    legal frame is not poisoned by a transaction that was left open.
    bodies.push(Box::new(|renderer| {
        let mut service = service();
        let labels_a = vec![label(&mut service, 4, 1, "skip me", 20.0, 60.0, [0, 0, 0, 255])];
        // The receipt from the previous frame is the baseline: a skip must not
        // add a new one, because it never opens or finishes a transaction.
        let before = renderer.last_resident_receipt().map(|receipt| receipt.submission);
        renderer.set_next_acquire(Some(SurfaceAcquire::Occluded));
        let skipped = renderer
            .draw_frame_with_resident_text(&[], labels_a, &mut service)
            .expect("a skipped frame is not an error");
        assert_eq!(skipped, PresentOutcome::Skipped);
        assert_eq!(
            renderer.last_resident_receipt().map(|receipt| receipt.submission),
            before,
            "a skipped frame finishes nothing, so it reports no new submission"
        );
        assert_no_open_transaction(renderer, "skipped frame");

        let labels_b = vec![label(&mut service, 4, 2, "drawn", 30.0, 70.0, [0, 0, 0, 255])];
        assert_eq!(
            draw_text_frame(renderer, labels_b, &mut service),
            PresentOutcome::Submitted,
            "the frame after a skip draws"
        );
        assert_published(renderer, "frame after a skip");
    }));

    // 6. A frame that fails after acquisition aborts instead of publishing.
    //    A hostile target size makes the prepare refuse, which is the failure
    //    that a caller can reach deterministically from a frame's own input.
    bodies.push(Box::new(|renderer| {
        let mut service = service();
        // A turn outside 0..4 is refused by `prepare`, so the frame errors and
        // must not leave the transaction it opened in place.
        let mut bad = label(&mut service, 5, 1, "bad turn", 20.0, 60.0, [0, 0, 0, 255]);
        bad.turn = 9;
        match renderer.draw_frame_with_resident_text(&[], vec![bad], &mut service) {
            Err(_) => {}
            Ok(outcome) => panic!("a refused turn must fail the frame, got {outcome:?}"),
        }
        assert!(
            renderer.last_resident_receipt().is_none(),
            "a failed frame must not report the previous frame's receipt"
        );
        assert_no_open_transaction(renderer, "failed frame");

        // The next legal frame must stage from scratch and publish normally.
        let good = vec![label(&mut service, 5, 2, "good", 20.0, 60.0, [0, 0, 0, 255])];
        assert_eq!(
            draw_text_frame(renderer, good, &mut service),
            PresentOutcome::Submitted,
            "a failed frame must not poison the next one"
        );
        assert_published(renderer, "frame after a failure");
    }));

    // 7. A frame whose staging pool is exhausted must park, not pretend it
    //    uploaded; the next frame must recover and draw. This is the R02 §2
    //    acceptance case on the real frame entry point rather than on the
    //    uploader alone.
    bodies.push(Box::new(|renderer| {
        let mut service = service();
        let device = renderer.device_for_test().clone();
        let queue = renderer.queue_for_test().clone();
        {
            let overlay = renderer
                .resident_text_mut()
                .expect("overlay is initialised");
            // Stage more than any legal slot: the next flush must park instead
            // of claiming the copies reached the encoder.
            overlay.exhaust_pool_for_test(&device, &queue);
        }

        // The frame has real text to stage, so it cannot be encoded.
        let labels = vec![label(&mut service, 7, 1, "parked", 20.0, 60.0, [0, 0, 0, 255])];
        let outcome = renderer
            .draw_frame_with_resident_text(&[], labels, &mut service)
            .expect("a parked frame is a skip, not an error");
        assert_eq!(
            outcome,
            PresentOutcome::Submitted,
            "the parked frame still presents the previous frame's target"
        );

        // What matters is that nothing was published: a parked frame's bytes
        // are in no submission, so publishing would claim the device holds
        // bytes it never received.
        let receipt = renderer
            .last_resident_receipt()
            .unwrap_or_else(|| panic!("a drawn frame leaves a receipt"));
        assert!(
            !receipt.published,
            "a parked frame must not publish its revision, got flush {:?}",
            receipt.flush
        );
        assert!(
            matches!(receipt.flush, FlushOutcome::Parked(_)),
            "the frame reports that it parked, got {:?}",
            receipt.flush
        );
        assert_no_open_transaction(renderer, "parked frame");

        // Recovery: the pool is released, and the next frame must stage and
        // publish normally, carrying the parked work rather than dropping it.
        {
            let device = renderer.device_for_test().clone();
            let overlay = renderer
                .resident_text_mut()
                .expect("overlay is initialised");
            assert!(
                overlay.recover_pool_for_test(&device),
                "the device must recycle the exhaustion submissions"
            );
        }
        let labels = vec![label(&mut service, 7, 2, "recovered", 20.0, 60.0, [0, 0, 0, 255])];
        assert_eq!(
            draw_text_frame(renderer, labels, &mut service),
            PresentOutcome::Submitted,
            "the frame after a park draws"
        );
        assert_published(renderer, "frame after a park");
    }));

    #[cfg(all(feature = "gpu-text", feature = "experimental-depth"))]
    bodies.push(Box::new(ordered_text_matches_t3));

    let mut event_loop = EventLoop::builder()
        .with_any_thread(true)
        .build()
        .expect("event loop");
    if std::env::var("GX_VISIBLE_TEXT_ACCEPTANCE").is_ok_and(|v| v == "1") {
        visible_acceptance::run(&mut event_loop);
    } else {
        drive(&mut event_loop, bodies);
    }
}

#[cfg(all(feature = "gpu-text", feature = "experimental-depth"))]
fn ordered_text_matches_t3(renderer: &mut SurfaceRenderer<'static>) {
    use matplotlib_gx_core::draw::frame::{FrameSlot, FrameTarget};
    use matplotlib_gx_core::render::primitives::text::{
        ClipRect, GlyphonPlacement, TextBatchRequest, TextLabelSpec,
    };
    let mut service = service();
    let shaped = label(&mut service, 0, 1, "8888", 0.0, 0.0, [0; 4]).shaped;
    let line = line();
    let lines = [request(&line)];
    let slots = [FrameSlot {
        slot: 0, target: FrameTarget::Line(0), zorder: 0.0, insertion_index: 0, clip: None,
    }];
    for (width, height) in [(WIDTH, HEIGHT), (WIDTH - 20, HEIGHT - 20)] {
        renderer.resize(width, height).unwrap();
        let mut request = TextBatchRequest {
            labels: vec![TextLabelSpec {
                id: TextLabelId::new(0, 1), shaped: shaped.clone(),
                placement: GlyphonPlacement::from_gx_baseline(20.25, 60.5, shaped.metrics.ascent_px, height),
                color: [180, 0, 0, 255], rotation_degrees: 0.0, visible: true,
                clip: Some(ClipRect { left_px: 22.0, top_px: 95.0, width_px: 18.0, height_px: 40.0 }),
                painter_rank: 0,
            }],
            target_width_px: width, target_height_px: height,
        };
        renderer.request_snapshot_for_acceptance();
        let (outcome, _) = renderer.draw_frame_depth_with_text_request(&lines, &[], &slots, request.clone(), &mut service).unwrap();
        assert_eq!(outcome, PresentOutcome::Submitted);
        assert!(renderer.last_resident_receipt().unwrap().published);
        let resident = renderer.take_snapshot_for_acceptance().unwrap();
        let mut count = 0;
        for (idx, pixel) in resident.rgba.chunks_exact(4).enumerate() {
            if pixel[0] > pixel[1] && pixel[1] == pixel[2] {
                let x = idx as u32 % width;
                let y = idx as u32 / width;
                assert!((22..40).contains(&x) && (height - 95..height - 55).contains(&y));
                count += 1;
            }
        }
        assert!(count > 0, "expected visible red glyph ink inside the clip");
        let t3 = renderer.prepare_depth_text_batch(&mut service, request.clone()).unwrap();
        renderer.request_snapshot_for_acceptance();
        renderer.draw_frame_depth_with_text_batch(&lines, &[], &slots, t3).unwrap();
        let reference = renderer.take_snapshot_for_acceptance().unwrap();
        assert_eq!(resident.rgba.iter().zip(&reference.rgba).filter(|(a,b)| a != b).count(), 0);
        assert!(renderer.last_resident_receipt().is_none());
        request.labels[0].id.slot = u32::MAX;
        renderer.request_snapshot_for_acceptance();
        renderer.draw_frame_depth_with_text_request(&lines, &[], &slots, request, &mut service).unwrap();
        assert!(renderer.last_resident_receipt().is_none());
        assert!(renderer.take_snapshot_for_acceptance().unwrap().rgba == reference.rgba);
    }
}
