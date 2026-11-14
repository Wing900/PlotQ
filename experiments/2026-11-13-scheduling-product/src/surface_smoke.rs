//! Round-3 Surface smoke for the product window path.
//!
//! Opens a real window, renders a fixed number of frames at each of two sizes,
//! and records what the display path actually did: present outcomes, frame
//! counts, resize confirmation, and the depth report when the strategy is the
//! ordered-MSAA route. No pixel readback happens on this path.
//!
//! Usage:
//!
//! ```text
//! scheduling-surface-smoke --strategy composite|ordered-msaa|auto
//!     [--frames 30] [--sizes 640x480,1280x720] [--out report.json]
//! ```
//!
//! The binary exits on its own after the last frame. It is a smoke, not a
//! benchmark: the numbers it records are counts and outcomes, not timings.
//!
//! `set_transparent_strategy` and `draw_frame_transparent` live behind the
//! product's `experimental-depth` feature, so this binary needs
//! `--features depth`. A default build still compiles and reports why.

#[cfg(not(feature = "depth"))]
fn main() {
    eprintln!(
        "scheduling-surface-smoke needs a build with --features depth: the \
         transparent strategy API is behind the product's experimental-depth feature"
    );
    std::process::exit(2);
}

#[cfg(feature = "depth")]
mod smoke {
    use std::env;
    use std::f64::consts::TAU;
    use std::fs;
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use matplotlib_gx_core::draw::frame::{FrameSlot, FrameTarget};
    use matplotlib_gx_core::model::{Line2D, LineData, LineId, LineStyle, LineUpdate};
    use matplotlib_gx_core::render::{
        Antialiasing, LineRenderRequest, LineView, PresentOutcome, RendererConfig, SurfaceRenderer,
        TransparentStrategy,
    };
    use serde_json::json;
    use winit::application::ApplicationHandler;
    use winit::dpi::PhysicalSize;
    use winit::event::WindowEvent;
    use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
    use winit::window::{Window, WindowId};

    const WINDOW_TITLE: &str = "GX scheduling product surface smoke";
    const POINT_COUNT: usize = 240;
    const DEFAULT_FRAMES: u32 = 30;
    const X_MIN: f64 = -0.18;
    const X_MAX: f64 = TAU + 0.18;
    const Y_MIN: f64 = -1.18;
    const Y_MAX: f64 = 1.18;

    pub fn main() -> Result<(), Box<dyn std::error::Error>> {
        let mut strategy = TransparentStrategy::Composite;
        let mut frames = DEFAULT_FRAMES;
        let mut sizes = vec![(640_u32, 480_u32), (1280, 720)];
        let mut out: Option<std::path::PathBuf> = None;

        let mut arguments = env::args().skip(1);
        while let Some(argument) = arguments.next() {
            match argument.as_str() {
                "--strategy" => {
                    let value = arguments.next().ok_or("--strategy needs a value")?;
                    strategy = match value.as_str() {
                        "composite" => TransparentStrategy::Composite,
                        "ordered-msaa" => TransparentStrategy::OrderedMsaa,
                        "auto" => TransparentStrategy::Auto,
                        other => return Err(format!("unknown strategy `{other}`").into()),
                    };
                }
                "--frames" => {
                    frames = arguments.next().ok_or("--frames needs a count")?.parse()?;
                }
                "--sizes" => {
                    let value = arguments.next().ok_or("--sizes needs a list")?;
                    let mut parsed = Vec::new();
                    for item in value.split(',') {
                        let (width, height) = item
                            .split_once('x')
                            .ok_or_else(|| format!("bad size `{item}`; expected WxH"))?;
                        parsed.push((width.parse::<u32>()?, height.parse::<u32>()?));
                    }
                    if parsed.is_empty() {
                        return Err("--sizes needs at least one size".into());
                    }
                    sizes = parsed;
                }
                "--out" => out = Some(arguments.next().ok_or("--out needs a path")?.into()),
                other => return Err(format!("unknown argument: {other}").into()),
            }
        }

        let event_loop = EventLoop::new()?;
        event_loop.set_control_flow(ControlFlow::Wait);
        let mut app = App {
            run: None,
            strategy,
            frames,
            sizes,
            out,
        };
        event_loop.run_app(&mut app)?;
        Ok(())
    }

    struct App {
        run: Option<Run>,
        strategy: TransparentStrategy,
        frames: u32,
        sizes: Vec<(u32, u32)>,
        out: Option<std::path::PathBuf>,
    }

    impl ApplicationHandler for App {
        fn resumed(&mut self, event_loop: &ActiveEventLoop) {
            if self.run.is_some() {
                return;
            }
            match Run::new(
                event_loop,
                self.strategy,
                self.frames,
                self.sizes.clone(),
                self.out.clone(),
            ) {
                Ok(run) => {
                    run.window.request_redraw();
                    self.run = Some(run);
                }
                Err(error) => {
                    eprintln!("surface smoke failed: {error}");
                    event_loop.exit();
                }
            }
        }

        fn window_event(
            &mut self,
            event_loop: &ActiveEventLoop,
            window_id: WindowId,
            event: WindowEvent,
        ) {
            let Some(run) = self.run.as_mut() else {
                return;
            };
            if run.window.id() != window_id {
                return;
            }
            match event {
                WindowEvent::CloseRequested => event_loop.exit(),
                WindowEvent::Resized(size) => {
                    if let Err(error) = run.resize(size) {
                        eprintln!("resize failed: {error}");
                        event_loop.exit();
                    }
                }
                WindowEvent::ScaleFactorChanged { .. } => {
                    let size = run.window.inner_size();
                    if let Err(error) = run.resize(size) {
                        eprintln!("scale-factor resize failed: {error}");
                        event_loop.exit();
                    }
                }
                WindowEvent::RedrawRequested => {
                    if let Err(error) = run.render_frame() {
                        eprintln!("draw failed: {error}");
                        event_loop.exit();
                    }
                    if run.done {
                        event_loop.exit();
                    }
                }
                _ => {}
            }
        }

        fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
            let Some(run) = self.run.as_ref() else {
                return;
            };
            if run.done {
                event_loop.exit();
                return;
            }
            run.window.request_redraw();
            event_loop.set_control_flow(ControlFlow::WaitUntil(
                Instant::now() + Duration::from_millis(16),
            ));
        }
    }

    struct SizePhase {
        width: u32,
        height: u32,
        requested: u32,
        submitted: u32,
        skipped: u32,
        depth_reports: u32,
        first_report: Option<serde_json::Value>,
    }

    struct Run {
        window: Arc<Window>,
        renderer: SurfaceRenderer<'static>,
        line: Line2D,
        view: LineView,
        strategy: TransparentStrategy,
        frames_per_size: u32,
        sizes: Vec<(u32, u32)>,
        size_index: usize,
        rendered_here: u32,
        phases: Vec<SizePhase>,
        resize_events: u32,
        resize_effective: u32,
        out: Option<std::path::PathBuf>,
        done: bool,
    }

    impl Run {
        fn new(
            event_loop: &ActiveEventLoop,
            strategy: TransparentStrategy,
            frames_per_size: u32,
            sizes: Vec<(u32, u32)>,
            out: Option<std::path::PathBuf>,
        ) -> Result<Self, Box<dyn std::error::Error>> {
            let (width, height) = sizes[0];
            let attributes = Window::default_attributes()
                .with_title(WINDOW_TITLE)
                .with_inner_size(PhysicalSize::new(width, height));
            let window = Arc::new(event_loop.create_window(attributes)?);
            let size = window.inner_size();
            if size.width == 0 || size.height == 0 {
                return Err("initial window has a zero client size".into());
            }
            let mut renderer = SurfaceRenderer::new(
                Arc::clone(&window),
                RendererConfig {
                    width: size.width,
                    height: size.height,
                    background_srgb8: [255, 255, 255, 255],
                    antialiasing: Antialiasing::Msaa4,
                        ..RendererConfig::default()
                    },
            )?;
            renderer.set_transparent_strategy(strategy);
            let line = Line2D::new(
                LineId::new(1),
                LineData::from_points(sample_pair(0.0)),
                LineStyle {
                    color: [0.0, 0.0, 0.0, 1.0],
                    width_points: 2.5,
                    visible: true,
                },
            )?;
            let view = line_view(&window, size)?;
            println!(
                "window ready: {}x{} physical px, strategy={strategy:?}, scale={:.2}",
                size.width,
                size.height,
                window.scale_factor()
            );
            Ok(Self {
                window,
                renderer,
                line,
                view,
                strategy,
                frames_per_size,
                sizes,
                size_index: 0,
                rendered_here: 0,
                phases: Vec::new(),
                resize_events: 0,
                resize_effective: 0,
                out,
                done: false,
            })
        }

        fn resize(&mut self, size: PhysicalSize<u32>) -> Result<(), Box<dyn std::error::Error>> {
            if size.width == 0 || size.height == 0 {
                self.renderer.resize(0, 0)?;
                return Ok(());
            }
            self.resize_events += 1;
            self.renderer.resize(size.width, size.height)?;
            self.view = line_view(&self.window, size)?;
            let expected = self.sizes[self.size_index];
            if (size.width, size.height) == expected {
                self.resize_effective += 1;
            }
            println!(
                "resized: {}x{} physical px (expected {}x{})",
                size.width, size.height, expected.0, expected.1
            );
            Ok(())
        }

        fn render_frame(&mut self) -> Result<(), Box<dyn std::error::Error>> {
            if self.done {
                return Ok(());
            }
            let size = self.window.inner_size();
            if size.width == 0 || size.height == 0 {
                self.renderer.resize(0, 0)?;
                return Ok(());
            }
            let phase = self.rendered_here as f64 / self.frames_per_size.max(1) as f64;
            self.line.commit(
                LineUpdate::new(self.line.revisions().commit)
                    .with_data(LineData::from_points(sample_pair(phase))),
            )?;
            let request = LineRenderRequest {
                line: &self.line,
                view: self.view,
                appearance: Default::default(),
                dash: None,
            };
            // The depth route assigns one depth per ordered slot, so the frame
            // needs exactly one slot per request. An empty slot list is a
            // structural rejection, not an unsupported frame.
            let slots = [FrameSlot {
                slot: 0,
                target: FrameTarget::Line(0),
                zorder: 0.0,
                insertion_index: 0,
                clip: None,
            }];
            let result = self
                .renderer
                .draw_frame_transparent(&[request], &[], &slots, &[]);
            let (outcome, frame_result) = match result {
                Ok(value) => value,
                Err(error) => {
                    self.record(SizePhase {
                        width: size.width,
                        height: size.height,
                        requested: 1,
                        submitted: 0,
                        skipped: 1,
                        depth_reports: 0,
                        first_report: Some(json!({ "error": error.to_string() })),
                    });
                    self.done = true;
                    self.finish()?;
                    return Ok(());
                }
            };
            self.record(SizePhase {
                width: size.width,
                height: size.height,
                requested: 1,
                submitted: u32::from(outcome == PresentOutcome::Submitted),
                skipped: u32::from(outcome != PresentOutcome::Submitted),
                depth_reports: 0,
                first_report: None,
            });
            if let Some(result) = frame_result {
                if let Some(entry) = self.phases.last_mut() {
                    if let Some(report) = result.depth_report {
                        entry.depth_reports += 1;
                        if entry.first_report.is_none() {
                            entry.first_report = Some(json!({
                                "route": result.route.to_string(),
                                "fallback": result.fallback.map(|reason| reason.to_string()),
                                "color_passes": report.color_passes,
                                "resolves": report.resolves,
                                "submits": report.submits,
                                "planned_draws": report.planned_draws,
                                "slots_drawn": report.slots_drawn,
                                "target_bytes": report.target_bytes,
                            }));
                        }
                    } else if entry.first_report.is_none() {
                        entry.first_report = Some(json!({
                            "route": result.route.to_string(),
                            "fallback": result.fallback.map(|reason| reason.to_string()),
                        }));
                    }
                }
            }
            self.rendered_here += 1;
            if self.rendered_here >= self.frames_per_size {
                self.size_index += 1;
                self.rendered_here = 0;
                if self.size_index >= self.sizes.len() {
                    self.done = true;
                    self.finish()?;
                    return Ok(());
                }
                let (width, height) = self.sizes[self.size_index];
                let _ = self
                    .window
                    .request_inner_size(PhysicalSize::new(width, height));
            }
            Ok(())
        }

        fn record(&mut self, mut entry: SizePhase) {
            if let Some(last) = self.phases.last_mut() {
                if last.width == entry.width && last.height == entry.height {
                    last.requested += entry.requested;
                    last.submitted += entry.submitted;
                    last.skipped += entry.skipped;
                    last.depth_reports += entry.depth_reports;
                    if last.first_report.is_none() {
                        last.first_report = entry.first_report.take();
                    }
                    return;
                }
            }
            self.phases.push(entry);
        }

        fn finish(&mut self) -> Result<(), Box<dyn std::error::Error>> {
            let report = json!({
                "schema": "gx.scheduling.surface-smoke/1",
                "strategy": format!("{:?}", self.strategy),
                "frames_per_size": self.frames_per_size,
                "requested_sizes": self.sizes.iter().map(|(w, h)| json!({"width": w, "height": h})).collect::<Vec<_>>(),
                "resize_events": self.resize_events,
                "resize_effective": self.resize_effective,
                "phases": self.phases.iter().map(|phase| json!({
                    "width": phase.width,
                    "height": phase.height,
                    "requested": phase.requested,
                    "submitted": phase.submitted,
                    "skipped": phase.skipped,
                    "depth_reports": phase.depth_reports,
                    "first_report": phase.first_report,
                })).collect::<Vec<_>>(),
                "readback_on_display_path": false,
            });
            let text = serde_json::to_string_pretty(&report)?;
            match &self.out {
                Some(path) => {
                    if let Some(parent) = path.parent() {
                        fs::create_dir_all(parent)?;
                    }
                    fs::write(path, text)?;
                    println!("wrote {}", path.display());
                }
                None => println!("{text}"),
            }
            Ok(())
        }
    }

    fn line_view(
        window: &Window,
        size: PhysicalSize<u32>,
    ) -> Result<LineView, Box<dyn std::error::Error>> {
        Ok(LineView::from_ranges(
            [X_MIN, X_MAX],
            [Y_MIN, Y_MAX],
            [f64::from(size.width), f64::from(size.height)],
            window.scale_factor() * 96.0,
        )?)
    }

    fn sample_pair(phase: f64) -> Vec<[f64; 2]> {
        (0..POINT_COUNT)
            .map(|index| {
                let fraction = index as f64 / (POINT_COUNT - 1) as f64;
                let x = TAU * fraction;
                let first = x.sin();
                let second = 0.72 * (2.0 * x + 0.6).sin();
                [x, first + (second - first) * phase]
            })
            .collect()
    }
}

#[cfg(feature = "depth")]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    smoke::main()
}
