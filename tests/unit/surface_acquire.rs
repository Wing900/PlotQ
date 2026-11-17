//! Surface acquisition contracts (SF02).
//!
//! A headless run cannot make a real window surface report `Lost`,
//! `Outdated` or `Occluded` on demand. `SurfaceRenderer::set_next_acquire`
//! forces one outcome for one frame, and every acquisition path in the
//! backend reads its reaction from the same table, so the injected and the
//! real outcome cannot drift apart.
//!
//! The reaction table itself is asserted in
//! `render::backends::surface::tests`, which runs without a device. This
//! target covers what a device is needed for: a skipped or failed acquisition
//! leaves the renderer's own state untouched and the next legal frame draws.
//!
//! Without `GX_GPU_TESTS=1` each case prints `gx-gpu-tests=off` and returns.

#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::sync::Arc;

use matplotlib_gx_core::model::{Line2D, LineData, LineId, LineStyle};
use matplotlib_gx_core::render::{
    PresentOutcome, RenderError, RendererConfig, SurfaceAcquire, SurfaceRenderer,
    primitives::stroke::{LineAppearance, LineRenderRequest, LineView},
};
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::platform::pump_events::EventLoopExtPumpEvents;
use winit::platform::windows::EventLoopBuilderExtWindows;
use winit::window::{Window, WindowId};

const WIDTH: u32 = 320;
const HEIGHT: u32 = 240;
const DPI: f64 = 100.0;

fn gpu_enabled() -> bool {
    std::env::var("GX_GPU_TESTS").is_ok_and(|value| value == "1")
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

/// Run one body against a live renderer on a hidden window.
///
/// `run_app` never returns on a hidden window: nothing asks for a redraw, so
/// the loop waits forever. `pump_app_events` gives the loop a bounded turn
/// instead, and a hard deadline keeps a stuck frame from hanging the suite.
///
/// `resize` reconfigures the surface synchronously, so a run that resizes the
/// window must give the driver a real window to do it on. The deadline is
/// generous because a software adapter can take a second per configure.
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

fn draw_once(renderer: &mut SurfaceRenderer<'static>) -> Result<PresentOutcome, RenderError> {
    let line = line();
    let requests = [request(&line)];
    let (outcome, _timing) = renderer.draw_frame_timed(&requests)?;
    Ok(outcome)
}

/// Run the case list on a fresh event loop.
///
/// This target has one test, so the loop is built once and dropped with it.
/// winit allows one loop per process; a second test here would have to share
/// this one rather than build another.
fn run_bodies(bodies: Vec<Body>) {
    let mut event_loop = EventLoop::builder()
        .with_any_thread(true)
        .build()
        .expect("event loop");
    drive(&mut event_loop, bodies);
}

/// Every case runs inside one event loop, in order.
///
/// winit allows one event loop per process, and a hidden window never asks for
/// a redraw, so all cases share one loop and one hidden window. SF02 covers
/// the acquisition branches; SF01 covers the skipped-frame counter and the
/// text target across resizes.
#[test]
fn surface_acquisition_outcomes_reach_the_frame() {
    if !gpu_enabled() {
        eprintln!("gx-gpu-tests=off: surface acquisition needs a device");
        return;
    }
    let mut bodies: Vec<Body> = Vec::new();

    bodies.push(Box::new(|renderer| {
        renderer.set_next_acquire(Some(SurfaceAcquire::Timeout));
        let outcome = draw_once(renderer).expect("a timeout is not an error");
        assert_eq!(outcome, PresentOutcome::Skipped);
        assert!(
            renderer.last_frame_stats().is_none(),
            "a skipped frame must not publish encoded draw stats"
        );
        assert!(
            !renderer.last_acquire_was_injected(),
            "a timeout comes from the window system, not from an injected draw"
        );
    }));

    bodies.push(Box::new(|renderer| {
        renderer.set_next_acquire(Some(SurfaceAcquire::Occluded));
        let outcome = draw_once(renderer).expect("an occluded window is not an error");
        assert_eq!(outcome, PresentOutcome::Skipped);
        assert!(renderer.last_frame_stats().is_none());
    }));

    bodies.push(Box::new(|renderer| {
        renderer.set_next_acquire(Some(SurfaceAcquire::Outdated));
        let outcome = draw_once(renderer).expect("an outdated surface is not an error");
        assert_eq!(outcome, PresentOutcome::Skipped);
        assert!(renderer.last_frame_stats().is_none());
        assert_eq!(
            renderer.next_acquire(),
            None,
            "one injection covers exactly one frame"
        );
    }));

    bodies.push(Box::new(|renderer| {
        renderer.set_next_acquire(Some(SurfaceAcquire::Lost));
        match draw_once(renderer) {
            Err(RenderError::Surface(message)) => assert!(!message.is_empty()),
            other => panic!("a lost surface must be RenderError::Surface, got {other:?}"),
        }
        assert!(renderer.last_frame_stats().is_none());
    }));

    bodies.push(Box::new(|renderer| {
        renderer.set_next_acquire(Some(SurfaceAcquire::Validation));
        match draw_once(renderer) {
            Err(RenderError::Surface(message)) => assert!(!message.is_empty()),
            other => panic!("a validation failure must be RenderError::Surface, got {other:?}"),
        }
    }));

    bodies.push(Box::new(|renderer| {
        renderer.set_next_acquire(Some(SurfaceAcquire::Occluded));
        assert_eq!(draw_once(renderer).expect("skip"), PresentOutcome::Skipped);
        let outcome = draw_once(renderer).expect("the following frame draws");
        assert_eq!(
            outcome,
            PresentOutcome::Submitted,
            "a skipped frame must not leave the renderer stuck"
        );
        assert!(renderer.last_frame_stats().is_some());
    }));

    bodies.push(Box::new(|renderer| {
        renderer.set_next_acquire(Some(SurfaceAcquire::Suboptimal));
        let outcome = draw_once(renderer).expect("injected suboptimal");
        assert_eq!(outcome, PresentOutcome::Skipped);
        assert!(
            renderer.last_acquire_was_injected(),
            "the skip came from an injected draw reaction, not from the window system"
        );
        assert!(renderer.last_frame_stats().is_none());
        let outcome = draw_once(renderer).expect("the real surface still draws");
        assert_eq!(outcome, PresentOutcome::Submitted);
        assert!(!renderer.last_acquire_was_injected());
    }));

    bodies.push(Box::new(|renderer| {
        let before = renderer.skipped_frames();
        assert_eq!(
            draw_once(renderer).expect("first frame"),
            PresentOutcome::Submitted
        );
        assert_eq!(
            renderer.skipped_frames(),
            before,
            "a submitted frame is not a skip"
        );
    }));

    bodies.push(Box::new(|renderer| {
        let before = renderer.skipped_frames();
        renderer.set_next_acquire(Some(SurfaceAcquire::Timeout));
        assert_eq!(
            draw_once(renderer).expect("timeout"),
            PresentOutcome::Skipped
        );
        assert_eq!(
            renderer.skipped_frames(),
            before + 1,
            "each skipped frame increments the counter exactly once"
        );
        assert_eq!(
            renderer.window_size(),
            (WIDTH, HEIGHT),
            "a skip leaves the window size untouched"
        );
    }));

    bodies.push(Box::new(|renderer| {
        let before = renderer.skipped_frames();
        renderer.resize(400, 300).expect("grow the window");
        assert_eq!(
            renderer.window_size(),
            (400, 300),
            "the window size follows the resize"
        );
        assert_eq!(
            renderer
                .text_target_size()
                .map(|size| size == renderer.window_size()),
            renderer.text_target_size().map(|_| true),
            "a resident text target is sized to the window"
        );
        assert_eq!(
            renderer.skipped_frames(),
            before,
            "reconfiguring the surface is not a skipped frame"
        );
    }));

    bodies.push(Box::new(|renderer| {
        renderer
            .resize(0, 0)
            .expect("a zero size suspends acquisition");
        let before = renderer.skipped_frames();
        assert_eq!(
            draw_once(renderer).expect("a suspended frame is not an error"),
            PresentOutcome::Skipped
        );
        assert_eq!(
            renderer.window_size(),
            (400, 300),
            "a zero-size resize leaves the window size untouched"
        );
        assert_eq!(
            renderer.text_target_size(),
            None,
            "a zero-size resize drops the resident text target with the overlay"
        );
        assert_eq!(
            renderer.skipped_frames(),
            before,
            "a suspended frame returns early, before acquisition, so it is not counted"
        );
    }));

    bodies.push(Box::new(|renderer| {
        renderer
            .resize(WIDTH, HEIGHT)
            .expect("restore the original size");
        assert_eq!(
            renderer.window_size(),
            (WIDTH, HEIGHT),
            "a shrink-then-restore round trip ends where it started"
        );
        assert_eq!(
            renderer
                .text_target_size()
                .map(|size| size == renderer.window_size()),
            renderer.text_target_size().map(|_| true),
            "a resident text target is sized to the restored window"
        );
        assert_eq!(
            draw_once(renderer).expect("draw after restore"),
            PresentOutcome::Submitted
        );
        assert!(renderer.last_frame_stats().is_some());
    }));

    run_bodies(bodies);
}
