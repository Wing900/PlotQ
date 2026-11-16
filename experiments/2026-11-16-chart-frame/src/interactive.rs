//! Visible interactive chart host; display has no CPU image readback.
mod scene;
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
            self.dirty = true;
        }
        if self.dirty {
            let previous_lines = self.scene.lines.len();
            self.scene.rebuild(size.width, size.height)?;
            if let Some(renderer) = self.renderer.as_mut() {
                for index in self.scene.lines.len()..previous_lines {
                    renderer.remove_line(matplotlib_gx_core::model::LineId::new(index as u64 + 1));
                }
            }
            self.dirty = false;
        }
        let renderer = self.renderer.as_mut().ok_or("renderer missing")?;
        let text = self.scene.text.as_ref().ok_or("text missing")?.clone();
        let text = renderer.prepare_depth_text_batch(&mut self.scene.service, text)?;
        let view = LineView::from_ranges(
            [0., size.width as f64],
            [0., size.height as f64],
            [size.width as f64, size.height as f64],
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
        let slots = (0..requests.len())
            .map(|i| FrameSlot {
                slot: i as u32,
                target: FrameTarget::Line(i as u32),
                zorder: i as f64,
                insertion_index: i as u64,
                clip: None,
            })
            .collect::<Vec<_>>();
        let (outcome, _) =
            renderer.draw_frame_depth_with_text_batch(&requests, &[], &slots, text)?;
        if outcome == PresentOutcome::Submitted {
            self.frames += 1;
            self.cpu_ms += start.elapsed().as_secs_f64() * 1000.;
        }
        let elapsed = self.stats_start.elapsed().as_secs_f64();
        if elapsed >= 1. {
            window.set_title(&format!("GX | {:.0} FPS | CPU frame {:.2} ms (incl acquire/present) | drag: pan / wheel: zoom / Space: animate / R: reset",self.frames as f64/elapsed,self.cpu_ms/self.frames.max(1) as f64));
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
            event_loop.exit();
        }
    }
    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::RedrawRequested => {
                if let Err(e) = self.draw() {
                    eprintln!("DRAW ERROR: {e}");
                    event_loop.exit();
                }
            }
            WindowEvent::Resized(s) => {
                if let Some(r) = self.renderer.as_mut() {
                    if let Err(e) = r.resize(s.width, s.height) {
                        eprintln!("RESIZE ERROR: {e}");
                        event_loop.exit();
                    }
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
                        self.scene.x = [0., 10.];
                        self.scene.y = [-1., 1.];
                        self.scene.phase = 0.;
                        self.dirty = true;
                    }
                    PhysicalKey::Code(KeyCode::Escape) => event_loop.exit(),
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
    };
    event_loop.run_app(&mut app)?;
    Ok(())
}
