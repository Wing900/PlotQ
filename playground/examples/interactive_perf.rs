//! Native FigureSurface worker for the explicitly requested interactive Agg comparison.
//! A separate controller supplies identical view commands to both real-window workers.
use matplotlib_gx_core::{
    model::{Line2D, LineData, LineId, LineStyle},
    render::{
        LineAppearance, LineRenderRequest, LineView, OffscreenRenderer, RendererConfig,
        backends::FigureSurface,
        chart::figure::{FigureFrame, FigureItem, FigurePrimitive, FigureResources},
    },
    text::{FontFaceRecord, FontManifest, FontRole, TextLimits, TextService},
};
use std::{
    error::Error,
    io::{self, BufRead, Write},
    sync::Arc,
    time::{Duration, Instant},
};
use winit::{
    application::ApplicationHandler,
    dpi::{PhysicalPosition, PhysicalSize},
    event::WindowEvent,
    event_loop::{ActiveEventLoop, EventLoop},
    window::{Window, WindowId},
};

const WIDTH: u32 = 1200;
const HEIGHT: u32 = 800;
const COLORS: [[u8; 3]; 5] = [
    [36, 87, 167],
    [221, 111, 97],
    [83, 153, 136],
    [155, 126, 187],
    [196, 150, 72],
];
type Result<T> = std::result::Result<T, Box<dyn Error>>;

struct Output {
    window: Arc<Window>,
    renderer: OffscreenRenderer,
    surface: FigureSurface,
    service: TextService,
    lines: Vec<Line2D>,
}
impl Output {
    fn new(events: &ActiveEventLoop, file: &str, points: usize) -> Result<Self> {
        let width = std::env::var("GX_BENCH_WIDTH").map_or(Ok(WIDTH), |v| v.parse())?;
        let height = std::env::var("GX_BENCH_HEIGHT").map_or(Ok(HEIGHT), |v| v.parse())?;
        let window = Arc::new(
            events.create_window(
                Window::default_attributes()
                    .with_title("GX interactive performance - five waveforms")
                    .with_inner_size(PhysicalSize::new(width, height))
                    .with_position(PhysicalPosition::new(40, 40))
                    .with_resizable(false),
            )?,
        );
        let bytes = std::fs::read(file)?;
        if points % 5 != 0 || bytes.len() != points * 16 {
            return Err("invalid data length".into());
        }
        let mut lines = Vec::new();
        for (index, data) in bytes.chunks_exact(points / 5 * 16).enumerate() {
            let mut vertices = Vec::with_capacity(points / 5);
            for pair in data.chunks_exact(16) {
                vertices.push([
                    f64::from_le_bytes(pair[..8].try_into()?),
                    f64::from_le_bytes(pair[8..].try_into()?),
                ]);
            }
            let rgb = COLORS[index].map(|v| f32::from(v) / 255.);
            lines.push(Line2D::new(
                LineId::new(index as u64 + 1),
                LineData::from_points(vertices),
                LineStyle {
                    color: [rgb[0], rgb[1], rgb[2], 1.],
                    width_points: 1.08,
                    visible: true,
                },
            )?);
        }
        let mut config = RendererConfig::new(width, height, [255; 4]);
        if std::env::var("GX_BENCH_MSAA").as_deref() == Ok("1") {
            config.antialiasing = matplotlib_gx_core::render::Antialiasing::None;
        }
        let renderer = OffscreenRenderer::new(config)?;
        eprintln!("adapter={:?}", renderer.info());
        let mut surface = renderer.create_figure_surface(Arc::clone(&window))?;
        surface.set_vsync(false)?;
        eprintln!(
            "present_mode={:?}; explicit_gpu_completion=true",
            surface.present_mode()
        );
        let manifest = FontManifest::new().with_face(FontFaceRecord {
            role: FontRole::Primary,
            family: "DejaVu Sans".into(),
            path: std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../src-core/gx-app/assets/DejaVuSans.ttf"),
            sha256: "3fdf69cabf06049ea70a00b5919340e2ce1e6d02b0cc3c4b44fb6801bd1e0d22".into(),
            face_index: 0,
            weight: 400,
            license: "assets/LICENSE_DEJAVU.txt".into(),
            covers_han: false,
        })?;
        let service = TextService::new(&manifest, TextLimits::default())?;
        Ok(Self {
            window,
            renderer,
            surface,
            service,
            lines,
        })
    }
    fn draw(&mut self, bounds: [f64; 4], profile: bool) -> Result<String> {
        let started = Instant::now();
        let size = self.window.inner_size();
        let view = LineView::from_ranges(
            [bounds[0], bounds[1]],
            [bounds[2], bounds[3]],
            [size.width as f64, size.height as f64],
            100.,
        )?;
        let strokes: Vec<_> = self
            .lines
            .iter()
            .map(|line| LineRenderRequest {
                line,
                view,
                appearance: LineAppearance::default(),
                dash: None,
            })
            .collect();
        let items: Vec<_> = (0..self.lines.len())
            .map(|index| FigureItem {
                primitive: FigurePrimitive::Stroke(index as u32),
                clip: None,
            })
            .collect();
        let prepared = started.elapsed().as_nanos();
        if profile {
            let (_, timing) = self.renderer.draw_composition_stamped(
                FigureFrame {
                    strokes: &strokes,
                    labels: &[],
                    items: &items,
                },
                &mut self.service,
                Default::default(),
            )?;
            return Ok(format!(
                "{},{},{},{}",
                timing.cpu_submit.as_nanos(),
                timing.completion_wait.as_nanos(),
                timing.gpu_frame.as_nanos(),
                timing.timestamp_read.as_nanos()
            ));
        }
        let draw_started = Instant::now();
        let receipt = self
            .renderer
            .draw_figure_on_surface(
                &mut self.surface,
                FigureFrame {
                    strokes: &strokes,
                    labels: &[],
                    items: &items,
                },
                &mut self.service,
                FigureResources::default(),
            )?
            .ok_or("surface skipped")?;
        let draw = draw_started.elapsed().as_nanos();
        let wait_started = Instant::now();
        self.renderer.wait_for_last_draw(Duration::from_secs(10))?;
        let wait = wait_started.elapsed().as_nanos();
        let stats = receipt.strokes.prepared;
        Ok(format!(
            "{prepared},{draw},{wait},{},{},{},{}",
            started.elapsed().as_nanos(),
            stats.point_upload_bytes,
            stats.data_point_scans,
            stats.buffer_creations
        ))
    }
}
struct App {
    data: String,
    points: usize,
    output: Option<Output>,
    error: Option<String>,
}
impl App {
    fn fail(&mut self, events: &ActiveEventLoop, error: impl std::fmt::Display) {
        eprintln!("ERROR {error}");
        self.error = Some(error.to_string());
        events.exit();
    }
    fn command(&mut self, events: &ActiveEventLoop, command: &str) -> Result<()> {
        if command == "QUIT" {
            events.exit();
            return Ok(());
        }
        let fields: Vec<_> = command.split_whitespace().collect();
        let Some(output) = self.output.as_mut() else {
            return Err("window not ready".into());
        };
        if fields.first() == Some(&"SNAPSHOT") && fields.len() == 2 {
            let image = output.renderer.readback()?;
            std::fs::write(fields[1], image.rgba)?;
            println!("SNAPSHOT");
            io::stdout().flush()?;
            return Ok(());
        }
        if fields.len() != 6 || !matches!(fields[0], "VIEW" | "PROFILE") {
            return Err("bad view command".into());
        }
        let bounds = [
            fields[2].parse()?,
            fields[3].parse()?,
            fields[4].parse()?,
            fields[5].parse()?,
        ];
        let profile = fields[0] == "PROFILE";
        let timing = output.draw(bounds, profile)?;
        println!(
            "{},{},{}",
            if profile { "PROFILE" } else { "FRAME" },
            fields[1],
            timing
        );
        io::stdout().flush()?;
        Ok(())
    }
}
impl ApplicationHandler<String> for App {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.output.is_some() {
            return;
        }
        match Output::new(events, &self.data, self.points) {
            Ok(mut output) => match output.draw([10., 90., -5.5, 5.5], false) {
                Ok(_) => {
                    let size = output.window.inner_size();
                    self.output = Some(output);
                    println!("READY,{},{}", size.width, size.height);
                    let _ = io::stdout().flush();
                }
                Err(error) => self.fail(events, error),
            },
            Err(error) => self.fail(events, error),
        }
    }
    fn user_event(&mut self, events: &ActiveEventLoop, command: String) {
        if let Err(error) = self.command(events, &command) {
            self.fail(events, error);
        }
    }
    fn window_event(&mut self, events: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        if let WindowEvent::CloseRequested = event {
            events.exit();
        }
    }
}
fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    if args.len() != 3 {
        return Err("usage: interactive_perf DATA.bin TOTAL_POINTS".into());
    }
    let events = EventLoop::<String>::with_user_event().build()?;
    let proxy = events.create_proxy();
    std::thread::spawn(move || {
        for line in io::stdin().lock().lines() {
            match line {
                Ok(line) => {
                    if proxy.send_event(line).is_err() {
                        return;
                    }
                }
                Err(_) => break,
            }
        }
        let _ = proxy.send_event("QUIT".into());
    });
    let mut app = App {
        data: args[1].clone(),
        points: args[2].parse()?,
        output: None,
        error: None,
    };
    events.run_app(&mut app)?;
    if let Some(error) = app.error {
        Err(error.into())
    } else {
        Ok(())
    }
}
