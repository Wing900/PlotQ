//! Minimal Windows GPU window demo for the new line route.
//!
//! The window, event loop and data live here. Rendering stays in
//! `matplotlib-gx-core::render::SurfaceRenderer`. Each frame commits new f64
//! data, the line route re-encodes on the data revision, and the GPU draws into
//! the acquired surface target. No pixel readback occurs on this path.
//!
//! `--bench N` records N submitted display frames and prints CPU phase
//! percentiles. The display path uses one draw submit plus present; readback is
//! not part of this path.
//!
//! `--composite N` (feature `composite`) presents N frames through the
//! experimental transparent composite entry, then exits. It keeps the same
//! one-submit, no-readback display contract.

use std::f64::consts::TAU;
use std::sync::Arc;
use std::time::{Duration, Instant};

use matplotlib_gx_core::model::{Line2D, LineData, LineId, LineStyle, LineUpdate};
use matplotlib_gx_core::render::{
    Antialiasing, LineRenderRequest, PresentOutcome, RendererConfig, SurfaceRenderer,
    line::{LineAppearance, LineView},
};
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowId};

#[cfg(feature = "composite")]
mod composite;

const WINDOW_TITLE: &str = "GX Surface Demo - GPU line";
const INITIAL_WIDTH: u32 = 1000;
const INITIAL_HEIGHT: u32 = 700;
const POINT_COUNT: usize = 240;

const X_MIN: f64 = -0.18;
const X_MAX: f64 = TAU + 0.18;
const Y_MIN: f64 = -1.18;
const Y_MAX: f64 = 1.18;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut point_count = POINT_COUNT;
    let mut bench_frames = 0_u64;
    let mut composite_frames = 0_u64;
    let mut arguments = std::env::args().skip(1);
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--points" => {
                point_count = arguments.next().ok_or("missing --points count")?.parse()?;
            }
            "--bench" => {
                bench_frames = arguments
                    .next()
                    .ok_or("missing --bench frame count")?
                    .parse()?;
            }
            "--composite" => {
                composite_frames = arguments
                    .next()
                    .ok_or("missing --composite frame count")?
                    .parse()?;
            }
            other => return Err(format!("unknown argument: {other}").into()),
        }
    }
    #[cfg(not(feature = "composite"))]
    if composite_frames > 0 {
        return Err("--composite needs the `composite` feature".into());
    }
    if point_count < 2 {
        return Err("point count must be at least 2".into());
    }
    let event_loop = EventLoop::new()?;
    event_loop.set_control_flow(ControlFlow::Wait);
    let mut app = App {
        demo: None,
        point_count,
        bench_frames,
        composite_frames,
    };
    event_loop.run_app(&mut app)?;
    Ok(())
}

struct App {
    demo: Option<Demo>,
    point_count: usize,
    bench_frames: u64,
    composite_frames: u64,
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.demo.is_some() {
            return;
        }
        match Demo::new(
            event_loop,
            self.point_count,
            self.bench_frames,
            self.composite_frames,
        ) {
            Ok(demo) => {
                demo.window.request_redraw();
                self.demo = Some(demo);
            }
            Err(error) => {
                eprintln!("window demo failed: {error}");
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
        let Some(demo) = self.demo.as_mut() else {
            return;
        };
        if demo.window.id() != window_id {
            return;
        }
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                if let Err(error) = demo.resize(size) {
                    eprintln!("resize failed: {error}");
                    event_loop.exit();
                }
            }
            WindowEvent::ScaleFactorChanged { .. } => {
                let size = demo.window.inner_size();
                if let Err(error) = demo.resize(size) {
                    eprintln!("scale-factor resize failed: {error}");
                    event_loop.exit();
                }
            }
            WindowEvent::RedrawRequested => {
                if let Err(error) = demo.render_frame() {
                    eprintln!("draw failed: {error}");
                    event_loop.exit();
                }
                if demo.bench_done {
                    event_loop.exit();
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if let Some(demo) = self.demo.as_ref() {
            if demo.bench_done {
                event_loop.exit();
            } else if demo.paused {
                event_loop.set_control_flow(ControlFlow::Wait);
            } else {
                demo.window.request_redraw();
                event_loop.set_control_flow(ControlFlow::WaitUntil(
                    Instant::now() + Duration::from_millis(16),
                ));
            }
        }
    }
}

struct DisplaySample {
    acquire_ns: u128,
    pack_ns: u128,
    write_ns: u128,
    submit_ns: u128,
    present_ns: u128,
    total_ns: u128,
    frame_interval_ns: u128,
}

struct Demo {
    window: Arc<Window>,
    renderer: SurfaceRenderer<'static>,
    line: Line2D,
    view: LineView,
    appearance: LineAppearance,
    point_count: usize,
    paused: bool,
    started: Instant,
    frames: u64,
    last_logged_frame: u64,
    bench_frames: u64,
    bench_samples: Vec<DisplaySample>,
    bench_done: bool,
    last_frame_start: Option<Instant>,
    #[cfg(feature = "composite")]
    composite: Option<composite::CompositeDemo>,
}

impl Demo {
    fn new(
        event_loop: &ActiveEventLoop,
        point_count: usize,
        bench_frames: u64,
        composite_frames: u64,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        #[cfg(not(feature = "composite"))]
        let _ = composite_frames;
        let attributes = Window::default_attributes()
            .with_title(WINDOW_TITLE)
            .with_inner_size(PhysicalSize::new(INITIAL_WIDTH, INITIAL_HEIGHT));
        let window = Arc::new(event_loop.create_window(attributes)?);
        let size = window.inner_size();
        if size.width == 0 || size.height == 0 {
            return Err("initial window has a zero client size".into());
        }
        let renderer = SurfaceRenderer::new(
            Arc::clone(&window),
            RendererConfig {
                width: size.width,
                height: size.height,
                background_srgb8: [255, 255, 255, 255],
                antialiasing: Antialiasing::Msaa4,
                ..RendererConfig::default()
            },
        )?;
        let line = Line2D::new(
            LineId::new(1),
            LineData::from_points(sample_pair(0.0, point_count)),
            LineStyle {
                color: [0.0, 0.0, 0.0, 1.0],
                width_points: 2.5,
                visible: true,
            },
        )?;
        let view = line_view(&window, size)?;
        println!(
            "window ready: {}x{} physical px, scale={:.2}, backend=DX12",
            size.width,
            size.height,
            window.scale_factor()
        );
        #[cfg(feature = "composite")]
        let composite = if composite_frames > 0 {
            Some(composite::CompositeDemo::new(
                point_count,
                composite_frames,
            )?)
        } else {
            None
        };
        Ok(Self {
            window,
            renderer,
            line,
            view,
            appearance: LineAppearance::default(),
            point_count,
            paused: false,
            started: Instant::now(),
            frames: 0,
            last_logged_frame: 0,
            bench_frames,
            bench_samples: Vec::new(),
            bench_done: false,
            last_frame_start: None,
            #[cfg(feature = "composite")]
            composite,
        })
    }

    fn resize(&mut self, size: PhysicalSize<u32>) -> Result<(), Box<dyn std::error::Error>> {
        if size.width == 0 || size.height == 0 {
            if !self.paused {
                println!("minimized: drawing paused");
            }
            self.paused = true;
            self.renderer.resize(0, 0)?;
            return Ok(());
        }
        let was_paused = self.paused;
        self.paused = false;
        self.renderer.resize(size.width, size.height)?;
        self.view = line_view(&self.window, size)?;
        println!(
            "{}: {}x{} physical px, line view updated",
            if was_paused { "restored" } else { "resized" },
            size.width,
            size.height
        );
        self.render_frame()
    }

    fn render_frame(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        if self.paused {
            return Ok(());
        }
        let size = self.window.inner_size();
        if size.width == 0 || size.height == 0 {
            self.paused = true;
            self.renderer.resize(0, 0)?;
            println!("minimized: drawing paused");
            return Ok(());
        }
        #[cfg(feature = "composite")]
        if let Some(composite) = self.composite.as_mut() {
            if composite.render(&mut self.renderer, self.view)? {
                self.bench_done = true;
            }
            return Ok(());
        }
        let frame_started = Instant::now();
        let elapsed = self.started.elapsed().as_secs_f64();
        let phase = 0.5 - 0.5 * (elapsed * TAU / 5.0).cos();
        self.line.commit(
            LineUpdate::new(self.line.revisions().commit)
                .with_data(LineData::from_points(sample_pair(phase, self.point_count))),
        )?;
        let request = LineRenderRequest {
            line: &self.line,
            view: self.view,
            appearance: self.appearance,
            dash: None,
        };
        if self.bench_frames > 0 {
            let (outcome, timing) = self.renderer.draw_frame_timed(&[request])?;
            self.frames += 1;
            if outcome == PresentOutcome::Submitted {
                let frame_interval = self
                    .last_frame_start
                    .map(|time| frame_started.duration_since(time))
                    .unwrap_or_default();
                self.last_frame_start = Some(frame_started);
                self.bench_samples.push(DisplaySample {
                    acquire_ns: timing.acquire.as_nanos(),
                    pack_ns: timing.cpu.pack.as_nanos(),
                    write_ns: timing.cpu.write.as_nanos(),
                    submit_ns: timing.cpu.submit.as_nanos(),
                    present_ns: timing.present.as_nanos(),
                    total_ns: timing.total.as_nanos(),
                    frame_interval_ns: frame_interval.as_nanos(),
                });
                if self.bench_samples.len() as u64 >= self.bench_frames {
                    self.print_bench(size);
                    self.bench_done = true;
                }
            }
            return Ok(());
        }
        match self.renderer.draw_line(request)? {
            PresentOutcome::Submitted => {
                self.frames += 1;
                if self.frames == 1 || self.frames - self.last_logged_frame >= 60 {
                    println!(
                        "frame {} submitted: {}x{}",
                        self.frames, size.width, size.height
                    );
                    self.last_logged_frame = self.frames;
                }
            }
            PresentOutcome::Skipped => {
                self.frames += 1;
                if self.frames == 1 || self.frames - self.last_logged_frame >= 60 {
                    println!("frame {} skipped by surface", self.frames);
                    self.last_logged_frame = self.frames;
                }
            }
        }
        Ok(())
    }

    fn print_bench(&self, size: PhysicalSize<u32>) {
        let read = |f: fn(&DisplaySample) -> u128| -> Vec<u128> {
            self.bench_samples.iter().map(f).collect()
        };
        println!(
            "bench frames={} points={} canvas={}x{}",
            self.bench_samples.len(),
            self.point_count,
            size.width,
            size.height
        );
        println!("stage p50_ms p95_ms max_ms");
        summarize("acquire", &read(|s| s.acquire_ns));
        summarize("pack", &read(|s| s.pack_ns));
        summarize("write", &read(|s| s.write_ns));
        summarize("submit", &read(|s| s.submit_ns));
        summarize("present", &read(|s| s.present_ns));
        summarize("total", &read(|s| s.total_ns));
        let intervals = read(|s| s.frame_interval_ns);
        summarize("frame_interval", &intervals);
        let median = percentile(&intervals, 0.5);
        if median > 0 {
            println!("observed_fps={:.2}", 1_000_000_000.0 / median as f64);
        }
    }
}

fn summarize(name: &str, values: &[u128]) {
    if values.is_empty() {
        println!("{name} n/a n/a n/a");
        return;
    }
    println!(
        "{name} {:.3} {:.3} {:.3}",
        percentile(values, 0.5) as f64 / 1_000_000.0,
        percentile(values, 0.95) as f64 / 1_000_000.0,
        *values.iter().max().unwrap_or(&0) as f64 / 1_000_000.0
    );
}

fn percentile(values: &[u128], fraction: f64) -> u128 {
    let mut ordered = values.to_vec();
    ordered.sort_unstable();
    let index = ((ordered.len() as f64 * fraction).ceil() as usize)
        .saturating_sub(1)
        .min(ordered.len() - 1);
    ordered[index]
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

/// One fixed data set for the demo. The GPU line draw is the only consumer.
fn sample_pair(phase: f64, points: usize) -> Vec<[f64; 2]> {
    (0..points)
        .map(|index| {
            let fraction = index as f64 / (points - 1) as f64;
            let x = TAU * fraction;
            let first = x.sin();
            let second = 0.72 * (2.0 * x + 0.6).sin();
            [x, first + (second - first) * phase]
        })
        .collect()
}
