//! Native GX mixed scene window and presentation smoke test.
use matplotlib_gx_core::{
    render::{
        Antialiasing, Mesh3dVertex, PresentOutcome, RenderError, RendererConfig, Scatter3dPoint,
        SurfaceRenderer,
        primitives::stroke::{LineAppearance, projected3d::Stroke3dStyle},
    },
    solve::camera3d::{Camera3dRequest, Projection3d},
};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use winit::{
    application::ApplicationHandler,
    dpi::PhysicalSize,
    event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{KeyCode, PhysicalKey},
    window::{Window, WindowId},
};
#[path = "native3d_window/celebrate.rs"]
mod celebrate;
#[path = "native3d_window/ingress.rs"]
mod ingress;
#[path = "native3d_window/input.rs"]
mod input;
#[path = "native3d_window/picking.rs"]
mod picking;
#[path = "native3d_window/scheduling.rs"]
mod scheduling;
#[path = "native3d_window/trace.rs"]
mod trace;

fn wave(x: f64, y: f64) -> f64 {
    0.30 * (12. * x.hypot(y)).cos() * (-0.8 * x.hypot(y)).exp()
}

fn install(gx: &mut SurfaceRenderer<'_>) -> Result<Camera3dRequest, RenderError> {
    let n = 129u32;
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for j in 0..n {
        for i in 0..n {
            let x = 2. * f64::from(i) / f64::from(n - 1) - 1.;
            let y = 2. * f64::from(j) / f64::from(n - 1) - 1.;
            let z = wave(x, y);
            let t = (z + 0.3) as f32 / 0.6;
            vertices.push(Mesh3dVertex {
                xyz: [x, y, z],
                rgb: [0.10 + t * 0.63, 0.33 + t * 0.5, 0.80 + t * 0.12],
            });
            if i + 1 < n && j + 1 < n {
                let a = j * n + i;
                indices.extend([a, a + 1, a + n, a + n, a + 1, a + n + 1]);
            }
        }
    }
    gx.set_mesh3d(&vertices, &indices)?;
    let slice: Vec<_> = (0..n)
        .map(|i| {
            let x = 2. * f64::from(i) / f64::from(n - 1) - 1.;
            [x, 0., wave(x, 0.) + 0.025]
        })
        .collect();
    gx.set_line3d(
        &slice,
        Stroke3dStyle {
            width_px: 3.,
            rgb_srgb: [1., 0.77, 0.26],
            appearance: LineAppearance::default(),
            projected_bounds: [[-0.125, 0.125]; 2],
        },
    )?;
    let points: Vec<_> = slice
        .iter()
        .step_by(8)
        .map(|&xyz| Scatter3dPoint {
            xyz,
            rgba: [1., 0.95, 0.77, 1.],
        })
        .collect();
    gx.set_scatter3d(&points, 6.)?;
    let camera = Camera3dRequest {
        limits: [[-1.2, 1.2], [-1.2, 1.2], [-0.6, 0.6]],
        box_aspect: [4., 4., 2.],
        zoom: 1.,
        elev_deg: 36.,
        azim_deg: -56.,
        roll_deg: 0.,
        distance: 10.,
        projection: Projection3d::Orthographic,
    };
    gx.set_axes3d(camera.limits, 5, [0.65, 0.74, 0.88])?;
    Ok(camera)
}
#[cfg(feature = "gpu-text")]
#[allow(dead_code)]
#[path = "../../../tests/fixtures/gx-t1-text/manifest.rs"]
mod manifest;

#[cfg(feature = "gpu-text")]
struct Labels {
    service: matplotlib_gx_core::text::TextService,
    titles: [Arc<matplotlib_gx_core::text::ShapedText>; 3],
}
#[cfg(feature = "gpu-text")]
impl Labels {
    fn new() -> Self {
        use matplotlib_gx_core::text::{TextLimits, TextService, TextStyle, TextWrap};
        let mut service = TextService::new(&manifest::latin_only(), TextLimits::default()).unwrap();
        let titles = ["X", "Y", "Z"].map(|title| {
            service
                .measure_handle(
                    title,
                    TextStyle {
                        font_size_pt: 15.,
                        dpi: 96.,
                        weight: 400,
                        italic: false,
                        wrap: TextWrap::None,
                    },
                )
                .unwrap()
                .0
        });
        Self { service, titles }
    }
}

struct App {
    #[cfg(feature = "gpu-text")]
    labels: Labels,
    state: Option<(Arc<Window>, SurfaceRenderer<'static>, Camera3dRequest)>,
    cursor: Option<(f64, f64)>,
    pointer_hint: Option<input::PointerHint>,
    drag: bool,
    spin: bool,
    smoke: bool,
    celebrate: bool,
    picking: Option<picking::Demo>,
    soak_seconds: Option<u64>,
    interaction_soak: Option<InteractionSoak>,
    soak_started: Option<Instant>,
    updates: u32,
    data: Option<std::path::PathBuf>,
    smoke_update: Option<std::path::PathBuf>,
    point_count: Option<usize>,
    startup_error: Option<String>,
    frames: u32,
    total: u32,
    start: Instant,
    last: Instant,
    gate: scheduling::FrameGate,
    idle_probe: Option<IdleProbe>,
    smoke_deadline: Instant,
    smoke_exercised: bool,
    last_title: String,
    occluded: bool,
    trace: Option<trace::Trace>,
}
struct InteractionSoak {
    duration: Duration,
    started: Option<Instant>,
    next: Instant,
    step: u64,
    executed: [u64; 6],
}
struct IdleProbe {
    deadline: Instant,
    total: u32,
    requests: u64,
    scatter: matplotlib_gx_core::render::Transfer3dStats,
    line: matplotlib_gx_core::render::Transfer3dStats,
}
impl App {
    fn smoke_frame_limits(&self) -> (u32, u32) {
        // Smoke verifies state transitions, not sustained throughput.
        if self
            .picking
            .as_ref()
            .is_some_and(|d| d.fixture_len() >= 100_000)
        {
            (2, 4)
        } else {
            (12, 30)
        }
    }
}
impl ApplicationHandler for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.state.is_some() {
            return;
        }
        let w = Arc::new(
            el.create_window(
                Window::default_attributes()
                    .with_title(if self.picking.is_some() {
                        "GX Picking | Drag a dot | A accept / D reject"
                    } else {
                        "GX native 3D"
                    })
                    .with_inner_size(PhysicalSize::new(960, 720)),
            )
            .unwrap(),
        );
        let size = w.inner_size();
        let mut gx = SurfaceRenderer::new(
            w.clone(),
            RendererConfig {
                antialiasing: Antialiasing::Msaa4,
                ..RendererConfig::new(size.width, size.height, [13, 20, 34, 255])
            },
        )
        .unwrap();
        let camera = if let Some(demo) = &self.picking {
            demo.upload(&mut gx).map(|()| picking::Demo::camera())
        } else if self.celebrate {
            celebrate::install(&mut gx)
        } else {
            install(&mut gx)
        }
        .unwrap();
        if let Some(path) = &self.data {
            match ingress::install(&mut gx, path) {
                Ok(n) => {
                    self.point_count = Some(n);
                    println!("loaded {n} points");
                }
                Err(e) => {
                    self.startup_error = Some(format!("{}: {e}", path.display()));
                    el.exit();
                    return;
                }
            }
        }
        self.gate.set_drawable(size.width > 0 && size.height > 0);
        if let (Some(trace), Some(demo)) = (&mut self.trace, &self.picking) {
            trace
                .ready(
                    demo.trace_view(camera, size),
                    [size.width, size.height],
                    w.scale_factor(),
                )
                .unwrap_or_else(|e| panic!("acceptance trace failed: {e}"));
        }
        self.state = Some((w, gx, camera));
        self.start = Instant::now();
        self.last = self.start;
    }
    fn window_event(&mut self, el: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let received = Instant::now();
        let (exercise_frame, timed_frame) = self.smoke_frame_limits();
        let Some((w, gx, camera)) = &mut self.state else {
            return;
        };
        if w.id() != id {
            return;
        }
        let traced = self
            .trace
            .as_mut()
            .and_then(|trace| trace::kind(&event).map(|kind| trace.begin(kind, received)));
        match event {
            WindowEvent::CloseRequested => {
                input::cancel_capture(
                    input::Boundary::Close,
                    self.picking.as_mut(),
                    &mut self.drag,
                    &mut self.cursor,
                );
                el.exit();
            }
            WindowEvent::Resized(s) => {
                input::cancel_capture(
                    input::Boundary::Resize,
                    self.picking.as_mut(),
                    &mut self.drag,
                    &mut self.cursor,
                );
                gx.resize(s.width, s.height).unwrap();
                self.gate
                    .set_drawable(!self.occluded && s.width > 0 && s.height > 0);
            }
            WindowEvent::Focused(false) => {
                input::cancel_capture(
                    input::Boundary::Focus,
                    self.picking.as_mut(),
                    &mut self.drag,
                    &mut self.cursor,
                );
                self.gate.mark_dirty();
            }
            WindowEvent::ScaleFactorChanged { .. } => {
                input::cancel_capture(
                    input::Boundary::Scale,
                    self.picking.as_mut(),
                    &mut self.drag,
                    &mut self.cursor,
                );
                self.gate.mark_dirty();
            }
            WindowEvent::Focused(true) => {
                self.cursor = input::current_cursor(w, self.pointer_hint);
                self.gate.mark_dirty();
            }
            WindowEvent::Occluded(occluded) => {
                self.occluded = occluded;
                if occluded {
                    input::cancel_capture(
                        input::Boundary::Occluded,
                        self.picking.as_mut(),
                        &mut self.drag,
                        &mut self.cursor,
                    );
                }
                let s = w.inner_size();
                self.gate
                    .set_drawable(!occluded && s.width > 0 && s.height > 0);
            }
            WindowEvent::CursorLeft { .. } if !self.drag => {
                self.cursor = None;
                if let Some(demo) = &mut self.picking {
                    demo.invalidate_selection();
                    self.gate.mark_dirty();
                }
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                self.drag = state == ElementState::Pressed;
                if self.drag && self.cursor.is_none() {
                    self.cursor = input::current_cursor(w, self.pointer_hint);
                }
                if let Some(demo) = &mut self.picking {
                    if self.drag {
                        let size = w.inner_size();
                        if !self.occluded && size.width > 0 && size.height > 0 {
                            if let Some((x, y)) = self.cursor {
                                if demo.press(*camera, size, [x, y]).is_some() {
                                    self.spin = false;
                                }
                            }
                        }
                    } else if demo.active() {
                        demo.release();
                    }
                }
                self.gate.mark_dirty();
            }
            WindowEvent::CursorMoved { position, .. } => {
                if let Some(demo) = self.picking.as_mut().filter(|d| d.active()) {
                    if demo.queue_motion([position.x, position.y]) {
                        self.gate.mark_dirty();
                    }
                } else {
                    if let Some((x, y)) = self.cursor.filter(|_| self.drag) {
                        camera.azim_deg += (position.x - x) * 0.35;
                        camera.elev_deg =
                            (camera.elev_deg + (position.y - y) * 0.3).clamp(-89., 89.);
                    }
                    self.gate.mark_dirty();
                }
                self.cursor = Some((position.x, position.y));
                self.pointer_hint = w.inner_position().ok().map(|origin| input::PointerHint {
                    pixel: (position.x, position.y),
                    origin,
                    size: w.inner_size(),
                    scale: w.scale_factor(),
                });
            }
            WindowEvent::MouseWheel { delta, .. }
                if !self.picking.as_ref().is_some_and(picking::Demo::active) =>
            {
                let step = match delta {
                    MouseScrollDelta::LineDelta(_, y) => f64::from(y),
                    MouseScrollDelta::PixelDelta(p) => p.y / 60.,
                };
                camera.zoom = (camera.zoom * (step * 0.12).exp()).clamp(0.35, 4.);
                self.gate.mark_dirty();
            }
            WindowEvent::KeyboardInput { event, .. }
                if event.state == ElementState::Pressed && !event.repeat =>
            {
                self.gate.mark_dirty();
                match event.physical_key {
                    PhysicalKey::Code(KeyCode::Space) => {
                        if !self.picking.as_ref().is_some_and(picking::Demo::active) {
                            self.spin = !self.spin;
                        }
                    }
                    PhysicalKey::Code(KeyCode::KeyR) => {
                        if let Some(path) = &self.data {
                            match ingress::install(gx, path) {
                                Ok(n) => {
                                    self.point_count = Some(n);
                                    println!("reloaded {n} points");
                                }
                                Err(e) => {
                                    eprintln!("{}: {e}; previous points retained", path.display())
                                }
                            }
                        }
                    }
                    PhysicalKey::Code(key @ (KeyCode::KeyA | KeyCode::KeyD)) => {
                        if let Some(demo) = &mut self.picking {
                            demo.mode(key == KeyCode::KeyA);
                        }
                    }
                    PhysicalKey::Code(KeyCode::KeyC) => {
                        if let Some(demo) = &mut self.picking {
                            demo.correct();
                        }
                    }
                    PhysicalKey::Code(KeyCode::KeyV) => {
                        if let Some(demo) = &mut self.picking {
                            demo.external_update();
                            self.drag = false;
                        }
                    }
                    PhysicalKey::Code(KeyCode::KeyO) => {
                        if let Some(demo) = &mut self.picking {
                            if !demo.active() {
                                self.spin = false;
                                demo.overlap(*camera);
                            }
                        }
                    }
                    PhysicalKey::Code(KeyCode::Tab) => {
                        if let Some(demo) = &mut self.picking {
                            if let Some((x, y)) = self.cursor {
                                demo.hover(*camera, w.inner_size(), [x, y]);
                            }
                            demo.cycle();
                        }
                    }
                    PhysicalKey::Code(KeyCode::Escape) => {
                        if let Some(demo) = self.picking.as_mut().filter(|d| d.active()) {
                            demo.cancel();
                            self.drag = false;
                        } else {
                            el.exit();
                        }
                    }
                    _ => {}
                }
            }
            WindowEvent::RedrawRequested => {
                // An OS redraw interrupts the controlled idle interval. It does
                // not excuse an application-requested frame during that interval.
                if let Some(probe) = self.idle_probe.take() {
                    assert_eq!(
                        self.gate.requests(),
                        probe.requests,
                        "idle interval requested redraw"
                    );
                    println!(
                        "C10 unsolicited redraw interrupted idle probe; restarting after frame"
                    );
                }
                self.gate.frame_started();
                let size = w.inner_size();
                if self.occluded || size.width == 0 || size.height == 0 {
                    self.gate.set_drawable(false);
                    return;
                }
                let now = Instant::now();
                if self.spin
                    && !self.drag
                    && !self.picking.as_ref().is_some_and(picking::Demo::active)
                {
                    camera.azim_deg += now.duration_since(self.last).as_secs_f64().min(0.05) * 35.;
                }
                if let Some(demo) = &mut self.picking {
                    if self.smoke && self.total >= timed_frame {
                        demo.begin_timed_smoke(*camera, size);
                    }
                    demo.flush_motion();
                    if let Some((x, y)) = self.cursor {
                        demo.hover(*camera, size, [x, y]);
                    }
                    demo.upload(gx).unwrap();
                    let title = format!(
                        "GX C10 | {} | selected {:?} | A/D/C owner | O overlap | Tab cycle | V update | Esc cancel",
                        demo.status,
                        demo.selected()
                    );
                    if title != self.last_title {
                        w.set_title(&title);
                        self.last_title = title;
                    }
                }
                self.last = now;
                #[allow(unused_mut)]
                let mut draw = |gx: &mut SurfaceRenderer<'static>, camera| {
                    #[cfg(feature = "gpu-text")]
                    return gx.draw_scene3d_with_labels(
                        camera,
                        &mut self.labels.service,
                        &self.labels.titles,
                        [217, 231, 250, 255],
                    );
                    #[cfg(not(feature = "gpu-text"))]
                    gx.draw_scene3d(camera)
                };
                let submitted = draw(gx, *camera).unwrap() == PresentOutcome::Submitted;
                self.gate.frame_finished(Instant::now(), submitted);
                if submitted {
                    if let (Some(trace), Some(demo)) = (&mut self.trace, &self.picking) {
                        trace
                            .submitted(
                                demo.trace_view(*camera, size),
                                [size.width, size.height],
                                w.scale_factor(),
                            )
                            .unwrap_or_else(|e| panic!("acceptance trace failed: {e}"));
                    }
                    self.frames += 1;
                    self.total += 1;
                    if self.smoke && !self.smoke_exercised && self.total >= exercise_frame {
                        self.smoke_exercised = true;
                        if let Some(demo) = &mut self.picking
                            && demo.fixture_len() == 3
                        {
                            demo.exercise(*camera, w.inner_size(), |state| {
                                state.upload(gx).unwrap();
                                assert_eq!(draw(gx, *camera).unwrap(), PresentOutcome::Submitted);
                                (gx.scatter3d_transfer_stats(), gx.line3d_transfer_stats())
                            });
                            demo.smoke_replace_scene(gx).unwrap();
                        }
                        if let Some(demo) = &mut self.picking
                            && demo.fixture_len() != 3
                        {
                            demo.exercise_dense(*camera, w.inner_size(), |state| {
                                state.upload(gx).unwrap();
                                assert_eq!(draw(gx, *camera).unwrap(), PresentOutcome::Submitted);
                                gx.scatter3d_transfer_stats()
                            });
                        }
                        if let Some(path) = &self.smoke_update {
                            let n = ingress::install(gx, path).unwrap();
                            assert_ne!(
                                Some(n),
                                self.point_count,
                                "smoke snapshots must have different counts"
                            );
                            self.point_count = Some(n);
                            assert_eq!(draw(gx, *camera).unwrap(), PresentOutcome::Submitted);
                            println!("updated to {n} points and submitted in the same window");
                        }
                        self.soak_started = Some(Instant::now());
                        let transfer_before =
                            (gx.scatter3d_transfer_stats(), gx.line3d_transfer_stats());
                        gx.resize(0, 0).unwrap();
                        assert_eq!(draw(gx, *camera).unwrap(), PresentOutcome::Skipped);
                        let s = w
                            .request_inner_size(PhysicalSize::new(800, 600))
                            .unwrap_or(PhysicalSize::new(800, 600));
                        gx.resize(s.width, s.height).unwrap();
                        camera.zoom = 1.2;
                        assert_eq!(draw(gx, *camera).unwrap(), PresentOutcome::Submitted);
                        if self.picking.is_some() {
                            let sd = gx
                                .scatter3d_transfer_stats()
                                .delta_since(transfer_before.0)
                                .unwrap();
                            let ld = gx
                                .line3d_transfer_stats()
                                .delta_since(transfer_before.1)
                                .unwrap();
                            assert_eq!(
                                (sd.source_bytes, ld.source_bytes, sd.buffer_creations),
                                (0, 0, 0)
                            );
                            assert_eq!((ld.buffer_creations, ld.bind_group_creations), (6, 2));
                            println!("C10 resize actual scatter={sd:?}; line={ld:?}");
                        }
                        println!("suspend, resize and zoom passed");
                        self.frames = 0;
                        self.start = Instant::now();
                    }
                }
                if let (Some(seconds), Some(start)) = (self.soak_seconds, self.soak_started) {
                    if self.total > 12 && self.total.is_multiple_of(120) && self.frames > 0 {
                        let next = if self.updates.is_multiple_of(2) {
                            &self.data
                        } else {
                            &self.smoke_update
                        };
                        let n = ingress::install(gx, next.as_ref().unwrap()).unwrap();
                        assert_ne!(Some(n), self.point_count);
                        self.point_count = Some(n);
                        self.updates += 1;
                        // Mark this frame count as handled, even if acquisition next skips.
                        assert_eq!(draw(gx, *camera).unwrap(), PresentOutcome::Submitted);
                        self.total += 1;
                    }
                    if start.elapsed().as_secs() >= seconds {
                        assert!(self.updates >= 2, "too few updates");
                        println!(
                            "soak complete: {}s, {} submitted frames, {} repeated replacements",
                            seconds, self.total, self.updates
                        );
                        el.exit();
                        return;
                    }
                }
                let elapsed = self.start.elapsed().as_secs_f64();
                if self.picking.is_none() && elapsed >= 2. && (!self.smoke || self.total > 12) {
                    let size = w.inner_size();
                    let status = format!(
                        "{} | {:.1} submitted FPS | {}x{} {:?} | Drag / Wheel / Space / R reload / Esc",
                        if self.celebrate {
                            "GX C09 / Starlight Ring"
                        } else {
                            "GX native 3D"
                        },
                        f64::from(self.frames) / elapsed,
                        size.width,
                        size.height,
                        gx.present_mode()
                    );
                    let status = if let Some(demo) = &self.picking {
                        format!(
                            "GX C10 | {} | A/D/C owner | O overlap | Tab cycle | V source update | Esc cancel / exit",
                            demo.status
                        )
                    } else {
                        status
                    };
                    w.set_title(&status);
                    println!("{status}");
                    if self.smoke && self.soak_seconds.is_none() {
                        if let Some(demo) = &self.picking {
                            assert!(
                                demo.timed_finished(),
                                "live delayed owner confirmation did not finish"
                            );
                        }
                        assert_eq!((size.width, size.height), (800, 600));
                        assert!(self.frames > 0);
                        el.exit();
                    }
                    self.frames = 0;
                    self.start = Instant::now();
                }
            }
            _ => {}
        }
        if let (Some(trace), Some(event), Some(demo)) = (&mut self.trace, traced, &self.picking) {
            let size = w.inner_size();
            trace
                .event(
                    event,
                    demo.trace_view(*camera, size),
                    [size.width, size.height],
                    w.scale_factor(),
                )
                .unwrap_or_else(|e| panic!("acceptance trace failed: {e}"));
        }
    }
    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        if el.exiting() {
            return;
        }
        let now = Instant::now();
        if self.smoke {
            assert!(now < self.smoke_deadline, "smoke watchdog expired");
        }
        let (_, timed_frame) = self.smoke_frame_limits();
        let Some((w, gx, camera)) = &mut self.state else {
            el.set_control_flow(ControlFlow::Wait);
            return;
        };
        if let Some(demo) = &mut self.picking {
            if demo.tick(now) {
                self.gate.mark_dirty();
            }
        }
        if let Some(soak) = &mut self.interaction_soak {
            let start = *soak.started.get_or_insert(now);
            let elapsed = now.duration_since(start);
            if elapsed >= soak.duration {
                let demo = self.picking.as_ref().unwrap();
                let (_, peak, rejected) = demo.scheduling_stats();
                assert!(peak <= 8);
                assert!(
                    soak.executed.iter().all(|&count| count > 0),
                    "incomplete mixed workload"
                );
                println!(
                    "C10 interaction soak complete: elapsed_ms={} submissions={} redraw_requests={} steps={:?} motion_queue={:?} rejected={}",
                    elapsed.as_millis(),
                    self.total,
                    self.gate.requests(),
                    soak.executed,
                    demo.scheduling_stats(),
                    rejected
                );
                println!(
                    "C10 lifetime scatter={:?}; line={:?}",
                    gx.scatter3d_transfer_stats(),
                    gx.line3d_transfer_stats()
                );
                el.exit();
                return;
            }
            if now >= soak.next {
                let size = w.inner_size();
                if !self.occluded
                    && size.width > 0
                    && size.height > 0
                    && self
                        .picking
                        .as_mut()
                        .unwrap()
                        .soak_step(soak.step, camera, size, gx)
                        .unwrap()
                {
                    soak.executed[soak.step as usize % 6] += 1;
                    self.gate.mark_dirty();
                }
                soak.step += 1;
                soak.next = Instant::now() + Duration::from_millis(800);
            }
        }
        let animation =
            (self.spin && !self.drag && !self.picking.as_ref().is_some_and(picking::Demo::active))
                || self.soak_seconds.is_some()
                || (self.smoke && (self.picking.is_none() || self.total <= timed_frame));
        if self.smoke
            && self
                .picking
                .as_ref()
                .is_some_and(picking::Demo::timed_finished)
            && self.total > timed_frame
            && !animation
            && self.gate.clean()
            && self.idle_probe.is_none()
        {
            self.idle_probe = Some(IdleProbe {
                deadline: now + Duration::from_millis(350),
                total: self.total,
                requests: self.gate.requests(),
                scatter: gx.scatter3d_transfer_stats(),
                line: gx.line3d_transfer_stats(),
            });
        }
        if let Some(probe) = self.idle_probe.as_ref().filter(|p| p.deadline <= now) {
            assert_eq!(self.total, probe.total, "idle interval submitted a frame");
            assert_eq!(
                self.gate.requests(),
                probe.requests,
                "idle interval requested redraw"
            );
            assert_eq!(
                gx.scatter3d_transfer_stats(),
                probe.scatter,
                "idle scatter transfers changed"
            );
            assert_eq!(
                gx.line3d_transfer_stats(),
                probe.line,
                "idle line transfers changed"
            );
            assert_eq!((w.inner_size().width, w.inner_size().height), (800, 600));
            println!(
                "C10 idle probe >=350 ms: 0 submissions, 0 application redraw requests, 0 data-line/scatter transfers"
            );
            if let Some(demo) = &self.picking {
                println!(
                    "C10 motion / queue peak / rejected: {:?}",
                    demo.scheduling_stats()
                );
            }
            el.exit();
            return;
        }
        let deadline = [
            self.interaction_soak
                .as_ref()
                .map(|s| s.next.min(s.started.unwrap_or(now) + s.duration)),
            self.picking.as_ref().and_then(picking::Demo::next_deadline),
            self.idle_probe.as_ref().map(|p| p.deadline),
            self.smoke.then_some(self.smoke_deadline),
        ]
        .into_iter()
        .flatten()
        .min();
        let schedule = self.gate.plan(now, animation, deadline);
        if schedule.request_redraw {
            w.request_redraw();
        }
        el.set_control_flow(
            schedule
                .wake_at
                .map_or(ControlFlow::Wait, ControlFlow::WaitUntil),
        );
    }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let now = Instant::now();
    let mut args = std::env::args_os().skip(1);
    let (mut smoke, mut data, mut smoke_update) = (false, None, None);
    let mut soak_seconds = None;
    let mut interaction_seconds = None;
    let mut trace_path = None;
    let mut celebrate = false;
    let mut picking = false;
    let mut count = 3;
    let mut picker = picking::Picker::Scan;
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--picking") => picking = true,
            Some("--picking-points") => {
                picking = true;
                count = args
                    .next()
                    .ok_or("missing point count")?
                    .to_str()
                    .ok_or("invalid point count")?
                    .parse()?;
                if !(2..=1_000_000).contains(&count) {
                    return Err("point count must be 2..=1000000".into());
                }
            }
            Some("--picker") => {
                picker = match args.next().as_deref().and_then(|s| s.to_str()) {
                    Some("scan") => picking::Picker::Scan,
                    Some("tiles32") => picking::Picker::Tiles(32),
                    Some("tiles64") => picking::Picker::Tiles(64),
                    _ => return Err("expected scan, tiles32 or tiles64".into()),
                };
            }
            Some("--celebrate") => celebrate = true,
            Some("--trace-input") => {
                trace_path = Some(std::path::PathBuf::from(
                    args.next().ok_or("missing trace file path")?,
                ));
            }
            Some("--smoke") => smoke = true,
            Some("--interaction-soak-seconds") => {
                let seconds = args
                    .next()
                    .ok_or("missing interaction soak duration")?
                    .to_str()
                    .ok_or("invalid duration")?
                    .parse::<u64>()?;
                if !(10..=3600).contains(&seconds) {
                    return Err("interaction soak duration must be 10..=3600 seconds".into());
                }
                interaction_seconds = Some(seconds);
            }
            Some("--soak-seconds") => {
                let seconds = args
                    .next()
                    .ok_or("missing soak duration")?
                    .to_str()
                    .ok_or("invalid soak duration")?
                    .parse::<u64>()?;
                if !(10..=3600).contains(&seconds) {
                    return Err("soak duration must be 10-3600 seconds".into());
                }
                soak_seconds = Some(seconds);
            }
            Some("--data") => data = Some(args.next().ok_or("--data needs a CSV path")?.into()),
            Some("--smoke-update") => {
                smoke_update = Some(args.next().ok_or("--smoke-update needs a CSV path")?.into())
            }
            _ => return Err(format!("unknown option: {arg:?}").into()),
        }
    }
    if smoke_update.is_some() && (!smoke || data.is_none()) {
        return Err("--smoke-update requires --smoke and --data".into());
    }
    if soak_seconds.is_some() && smoke_update.is_none() {
        return Err("--soak-seconds requires --smoke-update, --smoke and --data".into());
    }
    if picking && (celebrate || data.is_some()) {
        return Err(
            "--picking uses its own scene; cannot combine with --celebrate or --data".into(),
        );
    }
    if interaction_seconds.is_some() && (!picking || smoke || soak_seconds.is_some()) {
        return Err("interaction soak requires picking and excludes other smoke/soak modes".into());
    }
    let mut app = App {
        #[cfg(feature = "gpu-text")]
        labels: Labels::new(),
        state: None,
        cursor: None,
        pointer_hint: None,
        drag: false,
        spin: !picking,
        smoke,
        celebrate,
        picking: picking.then(|| picking::Demo::with_count(count, picker)),
        soak_seconds,
        soak_started: None,
        interaction_soak: interaction_seconds.map(|seconds| InteractionSoak {
            duration: Duration::from_secs(seconds),
            started: None,
            next: now,
            step: 0,
            executed: [0; 6],
        }),
        updates: 0,
        data,
        smoke_update,
        point_count: None,
        startup_error: None,
        frames: 0,
        total: 0,
        start: now,
        last: now,
        gate: scheduling::FrameGate::default(),
        idle_probe: None,
        smoke_deadline: now
            + if picking && count >= 100_000 {
                Duration::from_secs(60)
            } else {
                scheduling::smoke_budget(soak_seconds)
            },
        smoke_exercised: false,
        last_title: String::new(),
        occluded: false,
        trace: trace_path.as_deref().map(trace::Trace::new).transpose()?,
    };
    EventLoop::new()?.run_app(&mut app)?;
    if let Some(error) = app.startup_error {
        return Err(error.into());
    }
    Ok(())
}
