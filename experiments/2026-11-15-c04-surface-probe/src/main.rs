//! Bounded Surface lifecycle probe. No CPU pixel readback and no speed claims.
mod scene;
mod steps;
use matplotlib_gx_core::{
    model::Line2D,
    render::{Antialiasing, LineInstancing, RendererConfig, StorageStrategy, SurfaceRenderer},
};
use std::{error::Error, fs::OpenOptions, io::Write, path::PathBuf, sync::Arc, time::Instant};
use winit::{
    application::ApplicationHandler,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    window::{Window, WindowId},
};

struct App {
    output: PathBuf,
    visible: bool,
    started: Instant,
    window: Option<Arc<Window>>,
    renderer: Option<SurfaceRenderer<'static>>,
    lines: Vec<Line2D>,
    phase: usize,
    entered_phase: Option<usize>,
    size: [u32; 2],
    records: Vec<serde_json::Value>,
    error: Option<String>,
}
impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let result = (|| -> Result<(), Box<dyn Error>> {
            let window = Arc::new(
                event_loop.create_window(
                    Window::default_attributes()
                        .with_title("GX C04 Surface lifecycle probe")
                        .with_visible(self.visible)
                        .with_inner_size(winit::dpi::PhysicalSize::new(320, 240)),
                )?,
            );
            let mut renderer = SurfaceRenderer::new(
                window.clone(),
                RendererConfig {
                    width: 320,
                    height: 240,
                    antialiasing: Antialiasing::Msaa4,
                    storage: StorageStrategy::SharedArena,
                    instancing: LineInstancing::On,
                    ..RendererConfig::default()
                },
            )?;
            renderer.set_merge_points(true);
            renderer.set_skip_legacy_uniforms(true);
            self.lines = scene::lines()?;
            self.window = Some(window);
            self.renderer = Some(renderer);
            Ok(())
        })();
        if let Err(error) = result {
            self.error = Some(error.to_string());
            event_loop.exit();
        }
    }
    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        if matches!(event, WindowEvent::CloseRequested) {
            self.error = Some("probe closed before completion".into());
            event_loop.exit();
        }
    }
    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self.phase >= 20 {
            event_loop.exit();
            return;
        }
        if self.error.is_some() || self.renderer.is_none() {
            return;
        }
        if self.started.elapsed().as_secs() > 25 {
            self.error = Some("surface probe timed out".into());
            event_loop.exit();
            return;
        }
        match self.step() {
            Ok(true) => {
                self.phase += 1;
                if self.phase >= 20 {
                    event_loop.exit();
                }
            }
            Ok(false) => {}
            Err(error) => {
                self.error = Some(error.to_string());
                event_loop.exit();
            }
        }
    }
}
fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let output = PathBuf::from(args.next().ok_or("output JSON required")?);
    let visible = args.any(|arg| arg == "--visible");
    let mut app = App {
        output,
        visible,
        started: Instant::now(),
        window: None,
        renderer: None,
        lines: Vec::new(),
        phase: 0,
        entered_phase: None,
        size: [320, 240],
        records: Vec::new(),
        error: None,
    };
    let events = EventLoop::new()?;
    events.set_control_flow(ControlFlow::Poll);
    events.run_app(&mut app)?;
    let status = if app.error.is_none() && app.phase == 20 {
        "PASS"
    } else {
        "FAIL"
    };
    let result = serde_json::json!({"schema_version":1,"status":status,"window_visible":visible,
        "backend":"DX12 (forced by SurfaceRenderer)","samples":4,"pixel_readback_calls":0,
        "completed_phases":app.phase,"records":app.records,"error":app.error});
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&app.output)?;
    file.write_all(serde_json::to_string_pretty(&result)?.as_bytes())?;
    println!(
        "surface-probe status={status} phases={} visible={visible}",
        app.phase
    );
    if status != "PASS" {
        return Err("surface probe did not complete; inspect JSON".into());
    }
    Ok(())
}
