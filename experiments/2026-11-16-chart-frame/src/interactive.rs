//! Visible interactive chart host; display has no CPU image readback.
//!
//! Set `GX_SF01_TRACE=<path>` to record one JSON line per resize and per
//! redraw, so a minimize/restore session leaves evidence instead of a
//! screenshot. F9 flushes the trace to disk; closing the window flushes it
//! too.
mod frame_profile;
#[cfg(feature = "acceptance")]
#[path = "interactive/paired.rs"]
mod paired;
mod scene;
mod sf01;
use matplotlib_gx_core::{
    draw::frame::{FrameSlot, FrameTarget},
    render::primitives::stroke::{LineAppearance, LineRenderRequest, LineView},
    render::{PresentOutcome, RendererConfig, SurfaceRenderer},
};
use std::{sync::Arc, time::Instant};
use winit::{
    application::ApplicationHandler,
    event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{KeyCode, PhysicalKey},
    window::{Window, WindowId},
};

struct App {
    scene: scene::Scene,
    renderer: Option<SurfaceRenderer<'static>>,
    window: Option<Arc<Window>>,
    cursor: (f64, f64),
    dragging: bool,
    dirty: bool,
    animate: bool,
    last: Instant,
    stats_start: Instant,
    frames: u32,
    cpu_ms: f64,
    trace: Option<sf01::Trace>,
    profile: frame_profile::Profile,
    slots: Vec<FrameSlot>,
    failed: bool,
    #[cfg(feature = "acceptance")]
    paired: Option<paired::Run>,
}
impl App {
    fn draw(&mut self) -> scene::Result<()> {
        let Some(window) = self.window.as_ref() else {
            return Ok(());
        };
        let size = window.inner_size();
        if size.width < 240 || size.height < 200 {
            return Ok(());
        }
        let start = Instant::now();
        let dt = self.last.elapsed().as_secs_f64().min(0.1);
        self.last = Instant::now();
        if self.animate {
            self.scene.phase += dt;
        }
        let layout_changed = self.dirty;
        let previous_lines = self.scene.lines.len();
        let layout_started = Instant::now();
        if self.dirty {
            self.scene.rebuild_layout(size.width, size.height)?;
            self.dirty = false;
        }
        let layout_ms = if layout_changed {
            layout_started.elapsed().as_secs_f64() * 1000.
        } else {
            0.
        };
        let data_started = Instant::now();
        if self.animate || layout_changed {
            self.scene.update_curves()?;
        }
        let data_ms = if self.animate || layout_changed {
            data_started.elapsed().as_secs_f64() * 1000.
        } else {
            0.
        };
        let renderer = self.renderer.as_mut().ok_or("renderer missing")?;
        for index in self.scene.lines.len()..previous_lines {
            renderer.remove_line(matplotlib_gx_core::model::LineId::new(index as u64 + 1));
        }
        let text_started = Instant::now();
        let text = self.scene.text.as_ref().ok_or("text missing")?.clone();
        let text_ms = text_started.elapsed().as_secs_f64() * 1000.;
        let (vl, vb, vw, vh) = self.scene.viewport;
        let view = LineView::from_ranges(
            [0., size.width as f64],
            [0., size.height as f64],
            [vl + vw, vb + vh],
            100.,
        )?;
        let requests = self
            .scene
            .lines
            .iter()
            .map(|line| LineRenderRequest {
                line,
                view,
                appearance: LineAppearance::default(),
                dash: None,
            })
            .collect::<Vec<_>>();
        if self.slots.len() != requests.len() {
            self.slots = (0..requests.len())
                .map(|i| FrameSlot {
                    slot: i as u32,
                    target: FrameTarget::Line(i as u32),
                    zorder: i as f64,
                    insertion_index: i as u64,
                    clip: None,
                })
                .collect::<Vec<_>>();
        }
        #[cfg(feature = "acceptance")]
        if let Some(run) = self.paired.as_mut() {
            return run.draw(
                renderer,
                &requests,
                &self.slots,
                text,
                &mut self.scene.service,
            );
        }
        let (outcome, report) = renderer.draw_frame_depth_with_text_request(
            &requests,
            &[],
            &self.slots,
            text,
            &mut self.scene.service,
        )?;
        if outcome == PresentOutcome::Submitted {
            self.frames += 1;
            let total_ms = start.elapsed().as_secs_f64() * 1000.;
            self.cpu_ms += total_ms;
            if let Some(timing) = renderer.last_ordered_timing() {
                let ms = |duration: std::time::Duration| duration.as_secs_f64() * 1000.;
                self.profile.record(
                    [
                        layout_ms,
                        data_ms,
                        text_ms,
                        ms(timing.acquire),
                        ms(timing.prepare),
                        ms(timing.encode),
                        ms(timing.submit),
                        ms(timing.present),
                        total_ms,
                    ],
                    serde_json::json!({
                        "curves": self.scene.curve_count,
                        "points_per_curve": self.scene.points_per_curve,
                        "animated": self.animate,
                        "layout_changed": layout_changed,
                        "shaping_calls": self.scene.service.shaping_calls(),
                        "upload_bytes": report.as_ref().map(|report| report.upload_bytes),
                        "planned_draws": report.as_ref().map(|report| report.planned_draws),
                        "resident_text": renderer.last_resident_receipt().is_some_and(|receipt| receipt.published),
                        "present_mode": format!("{:?}", renderer.present_mode()),
                    }),
                )?;
            }
        }
        let elapsed = self.stats_start.elapsed().as_secs_f64();
        if elapsed >= 1. {
            let phases = self.profile.finish_interval()?;
            window.set_title(&format!("GX | {}x{} | {:.0} submit FPS | frame {:.2} ms | data {:.2} / text {:.2} / stroke {:.2} / encode {:.2} / acquire {:.2} ms | Space: animate", self.scene.curve_count, self.scene.points_per_curve, self.frames as f64/elapsed, self.cpu_ms/self.frames.max(1) as f64, phases[1], phases[2], phases[4], phases[5], phases[3]));
            self.frames = 0;
            self.cpu_ms = 0.;
            self.stats_start = Instant::now();
        }
        Ok(())
    }
}
impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let result = (|| -> scene::Result<()> {
            let window = Arc::new(
                event_loop.create_window(
                    Window::default_attributes()
                        .with_title("GX interactive - starting")
                        .with_inner_size(winit::dpi::PhysicalSize::new(1000, 700)),
                )?,
            );
            self.renderer = Some(SurfaceRenderer::new(
                window.clone(),
                RendererConfig::new(1000, 700, [255; 4]),
            )?);
            let renderer = self.renderer.as_mut().ok_or("renderer missing")?;
            renderer.set_vsync(false)?;
            eprintln!("PRESENT_MODE={:?}", renderer.present_mode());
            self.window = Some(window);
            Ok(())
        })();
        if let Err(e) = result {
            eprintln!("INIT ERROR: {e}");
            self.failed = true;
            event_loop.exit();
        }
    }
    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        #[cfg(feature = "acceptance")]
        if self.paired.is_some()
            && matches!(
                &event,
                WindowEvent::MouseInput { .. }
                    | WindowEvent::MouseWheel { .. }
                    | WindowEvent::CursorMoved { .. }
                    | WindowEvent::KeyboardInput { .. }
            )
        {
            return;
        }
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::RedrawRequested => {
                if let Err(e) = self.draw() {
                    eprintln!("DRAW ERROR: {e}");
                    self.failed = true;
                    event_loop.exit();
                }
                #[cfg(feature = "acceptance")]
                if self.paired.as_ref().is_some_and(paired::Run::done) {
                    event_loop.exit();
                }
                if let Some(trace) = self.trace.as_mut() {
                    if let Some(r) = self.renderer.as_ref() {
                        trace.record_redraw(
                            r.window_size(),
                            r.text_target_size(),
                            r.skipped_frames(),
                        );
                    }
                }
            }
            WindowEvent::Resized(s) => {
                let before = self
                    .renderer
                    .as_ref()
                    .map(|r| (r.window_size(), r.text_target_size()));
                if let Some(r) = self.renderer.as_mut() {
                    if let Err(e) = r.resize(s.width, s.height) {
                        eprintln!("RESIZE ERROR: {e}");
                        self.failed = true;
                        event_loop.exit();
                    }
                }
                if let (Some(trace), Some(r)) = (self.trace.as_mut(), self.renderer.as_ref()) {
                    trace.record(
                        "resize",
                        s.width,
                        s.height,
                        before.map(|b| b.0),
                        before.and_then(|b| b.1),
                        r.window_size(),
                        r.text_target_size(),
                        r.skipped_frames(),
                    );
                }
                self.dirty = true;
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => self.dragging = state == ElementState::Pressed,
            WindowEvent::CursorMoved { position, .. } => {
                if self.dragging {
                    let dx = (position.x - self.cursor.0) / self.scene.plot.2
                        * (self.scene.x[1] - self.scene.x[0]);
                    let dy = (position.y - self.cursor.1) / self.scene.plot.3
                        * (self.scene.y[1] - self.scene.y[0]);
                    for x in &mut self.scene.x {
                        *x -= dx;
                    }
                    for y in &mut self.scene.y {
                        *y += dy;
                    }
                    self.dirty = true;
                }
                self.cursor = (position.x, position.y);
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let steps = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y as f64,
                    MouseScrollDelta::PixelDelta(p) => p.y / 80.,
                };
                let factor = (-steps * 0.12).exp().clamp(0.5, 2.);
                for range in [&mut self.scene.x, &mut self.scene.y] {
                    let c = (range[0] + range[1]) * 0.5;
                    let half = ((range[1] - range[0]) * factor * 0.5).clamp(1e-6, 1e6);
                    *range = [c - half, c + half];
                }
                self.dirty = true;
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                match event.physical_key {
                    PhysicalKey::Code(KeyCode::Space) => self.animate = !self.animate,
                    PhysicalKey::Code(KeyCode::KeyR) => {
                        self.scene.x = [-1.6, 1.6];
                        self.scene.y = [-1.6, 1.6];
                        self.scene.phase = 0.;
                        self.dirty = true;
                    }
                    PhysicalKey::Code(KeyCode::Escape) => event_loop.exit(),
                    PhysicalKey::Code(KeyCode::F9) => {
                        if let Some(trace) = self.trace.as_mut() {
                            let _ = trace.write();
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    fn about_to_wait(&mut self, _: &ActiveEventLoop) {
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }
}
fn main() -> scene::Result<()> {
    let event_loop = EventLoop::new()?;
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = App {
        scene: scene::Scene::new()?,
        renderer: None,
        window: None,
        cursor: (0., 0.),
        dragging: false,
        dirty: true,
        animate: false,
        last: Instant::now(),
        stats_start: Instant::now(),
        frames: 0,
        cpu_ms: 0.,
        trace: sf01::Trace::from_env(),
        profile: frame_profile::Profile::new()?,
        slots: Vec::new(),
        failed: false,
        #[cfg(feature = "acceptance")]
        paired: paired::Run::from_env()?,
    };
    event_loop.run_app(&mut app)?;
    if app.failed {
        return Err("interactive chart failed; see stderr".into());
    }
    #[cfg(feature = "acceptance")]
    if app.paired.as_ref().is_some_and(|run| !run.done()) {
        return Err("paired chart run ended before all samples completed".into());
    }
    Ok(())
}
