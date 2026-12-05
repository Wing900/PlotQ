use plotq_core::{
    render::{
        Mesh3dVertex, OffscreenRenderer, RendererConfig,
        backends::{
            FigureSurface,
            scene3d::{Scene3d, Scene3dChange, Scene3dFrame},
        },
        primitives::text::{TextLabelId, resident::OverlayLabel},
    },
    solve::camera3d::{Camera3dRequest, Projection3d, solve_camera3d},
    text::{FontFaceRecord, FontManifest, FontRole, TextLimits, TextService, TextStyle, TextWrap},
};
use std::{
    error::Error,
    io::{self, BufRead, Write},
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};
use winit::{
    application::ApplicationHandler,
    dpi::PhysicalSize,
    event::{ElementState, MouseButton, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{KeyCode, PhysicalKey},
    window::{Window, WindowId},
};
type Result<T> = std::result::Result<T, Box<dyn Error>>;
const W: u32 = 1920;
const H: u32 = 1080;
const N: usize = 129;
#[derive(Clone, Copy, PartialEq)]
struct Params {
    a: f64,
    k: f64,
    phase: f64,
    angle: usize,
}
impl Default for Params {
    fn default() -> Self {
        Self {
            a: 0.65,
            k: 3.5,
            phase: 0.4,
            angle: 80,
        }
    }
}
fn camera(angle: usize) -> Camera3dRequest {
    Camera3dRequest {
        limits: [[-2., 2.], [-2., 2.], [-1.2, 1.2]],
        box_aspect: [4., 4., 2.4],
        zoom: 1.6,
        elev_deg: 30.,
        azim_deg: -135. + angle as f64,
        roll_deg: 0.,
        distance: 10.,
        projection: Projection3d::Orthographic,
    }
}
fn bounds() -> [[f64; 2]; 2] {
    [
        [-0.125 * W as f64 / H as f64, 0.125 * W as f64 / H as f64],
        [-0.125, 0.125],
    ]
}
fn matrices(angle: usize) -> Result<serde_json::Value> {
    let request = camera(angle);
    let c = solve_camera3d(request)
        .map_err(|e| format!("{e:?}"))?
        .with_projected_bounds(bounds())
        .map_err(|e| format!("{e:?}"))?;
    let m = c.data_to_clip_matrix();
    let range = (0..3)
        .map(|i| (m[2][i] * (request.limits[i][1] - request.limits[i][0])).abs() * 0.5)
        .sum::<f64>();
    let center = request.limits.map(|p| (p[0] + p[1]) * 0.5);
    let zc = c.project_homogeneous(center).ok_or("bad center")?[2];
    let f = 0.49 * m[3][3] / range;
    let mut depth = m[2].map(|v| v * f);
    depth[3] += -zc * f + 0.5 * m[3][3];
    Ok(serde_json::json!({"native":m,"clip":[m[0].map(|v|8.*v),m[1].map(|v|8.*v),depth,m[3]]}))
}
struct Engine {
    renderer: OffscreenRenderer,
    scene: Scene3d,
    service: TextService,
    previous: Option<Params>,
    grid: Vec<[f64; 3]>,
    ui: bool,
}
impl Engine {
    fn new(root: &PathBuf, ui: bool) -> Result<Self> {
        let fontroot = root.join("../raster-quality");
        let font: serde_json::Value =
            serde_json::from_slice(&std::fs::read(fontroot.join("font.json"))?)?;
        let manifest = FontManifest::new().with_face(FontFaceRecord {
            role: FontRole::Primary,
            family: "DejaVu Sans".into(),
            path: fontroot.join("font.ttf"),
            sha256: font["sha256"].as_str().unwrap().into(),
            face_index: 0,
            weight: 400,
            license: "DejaVu".into(),
            covers_han: false,
        })?;
        let service = TextService::new(&manifest, TextLimits::default())?;
        let mut renderer = OffscreenRenderer::new(RendererConfig::new(W, H, [255; 4]))?;
        if ui {
            renderer.init_resident_text(2, 512, 2048, 256)?;
        }
        eprintln!(
            "{:?}; benchmark=offscreen completed GPU frame; VSync=N/A",
            renderer.info()
        );
        let scene = Scene3d::new(&renderer)?;
        let mut grid = Vec::with_capacity(N * N);
        for j in 0..N {
            for i in 0..N {
                let x = -2. + 4. * i as f64 / (N - 1) as f64;
                let y = -2. + 4. * j as f64 / (N - 1) as f64;
                grid.push([x, y, x.hypot(y)]);
            }
        }
        Ok(Self {
            renderer,
            scene,
            service,
            previous: None,
            grid,
            ui,
        })
    }
    fn draw(
        &mut self,
        p: Params,
        surface: Option<&mut FigureSurface>,
    ) -> Result<serde_json::Value> {
        let started = Instant::now();
        let changed = self
            .previous
            .is_none_or(|old| old.a != p.a || old.k != p.k || old.phase != p.phase);
        let mut changes = Vec::new();
        if changed {
            let points = self
                .grid
                .iter()
                .map(|g| {
                    [
                        g[0],
                        g[1],
                        p.a * (p.k * g[2] - p.phase).sin() * (-0.18 * g[2] * g[2]).exp(),
                    ]
                })
                .collect::<Vec<_>>();
            let mut vertices = Vec::with_capacity((N - 1) * (N - 1) * 6);
            for j in 0..N - 1 {
                for i in 0..N - 1 {
                    let a = j * N + i;
                    for ids in [[a, a + 1, a + N], [a + 1, a + N + 1, a + N]] {
                        let q = ids.map(|id| points[id]);
                        let u = std::array::from_fn::<_, 3, _>(|i| q[1][i] - q[0][i]);
                        let v = std::array::from_fn::<_, 3, _>(|i| q[2][i] - q[0][i]);
                        let n = [
                            u[1] * v[2] - u[2] * v[1],
                            u[2] * v[0] - u[0] * v[2],
                            u[0] * v[1] - u[1] * v[0],
                        ];
                        let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
                        let diffuse = ((-0.36 * n[0] - 0.48 * n[1] + 0.8 * n[2]) / len).max(0.);
                        let shade = 0.35 + 0.65 * diffuse;
                        let rgb = [
                            (0.26 * shade) as f32,
                            (0.62 * shade) as f32,
                            (0.6 * shade) as f32,
                        ];
                        for xyz in q {
                            vertices.push(Mesh3dVertex { xyz, rgb });
                        }
                    }
                }
            }
            let indices = (0..vertices.len() as u32).collect();
            changes.push(Scene3dChange::Mesh {
                id: 1,
                vertices,
                indices,
            });
        }
        let built = started.elapsed().as_nanos();
        let mut labels = Vec::new();
        if self.ui {
            for (i, (value, x)) in [
                (format!("A {:.2}   |{}|", p.a, bar(p.a / 0.95)), 64.),
                (
                    format!(
                        "k {:.2}   |{}|    Space: animate   R: reset",
                        p.k,
                        bar((p.k - 0.5) / 5.5)
                    ),
                    580.,
                ),
            ]
            .into_iter()
            .enumerate()
            {
                let shaped = self
                    .service
                    .measure(
                        &value,
                        TextStyle {
                            font_size_pt: 18.,
                            dpi: 72.,
                            weight: 400,
                            italic: false,
                            wrap: TextWrap::None,
                        },
                    )?
                    .shaped;
                labels.push(OverlayLabel {
                    id: TextLabelId::new(i as u32, 0),
                    shaped,
                    pen_x: x,
                    baseline_y: H as f64 - 55.,
                    color: [35, 42, 44, 255],
                    clip: None,
                    painter_rank: i as u32,
                    turn: 0,
                });
            }
        }
        let submit_start = Instant::now();
        let receipt = self
            .renderer
            .draw_managed_scene3d(
                &mut self.scene,
                Scene3dFrame {
                    camera: camera(p.angle),
                    bounds: bounds(),
                    clip: [0, 0, W, H],
                    changes,
                    active: &[1],
                    labels: &labels,
                },
                &mut self.service,
                surface,
            )?
            .ok_or("skipped surface")?;
        let submit = submit_start.elapsed().as_nanos();
        let wait_start = Instant::now();
        self.renderer.wait_for_last_draw(Duration::from_secs(10))?;
        let wait = wait_start.elapsed().as_nanos();
        self.previous = Some(p);
        Ok(
            serde_json::json!({"build_ns":built,"submit_ns":submit,"gpu_wait_ns":wait,"complete_ns":started.elapsed().as_nanos(),"geometry_upload_bytes":receipt.geometry_upload_bytes,"camera_upload_bytes":receipt.camera_upload_bytes}),
        )
    }
}
fn bar(t: f64) -> String {
    (0..25)
        .map(|i| {
            if i == (t.clamp(0., 1.) * 24.).round() as usize {
                'O'
            } else {
                '-'
            }
        })
        .collect()
}
struct Gui {
    engine: Engine,
    window: Option<Arc<Window>>,
    surface: Option<FigureSurface>,
    params: Params,
    cursor: [f64; 2],
    drag_start: [f64; 2],
    held: bool,
    drag: u8,
    animate: bool,
    last: Instant,
    error: Option<String>,
}
impl ApplicationHandler for Gui {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        let result = (|| -> Result<()> {
            let window = Arc::new(
                events.create_window(
                    Window::default_attributes()
                        .with_title("PlotQ math wave - drag A/k bars, drag scene to rotate")
                        .with_resizable(false)
                        .with_inner_size(PhysicalSize::new(W, H)),
                )?,
            );
            let mut surface = self
                .engine
                .renderer
                .create_figure_surface(Arc::clone(&window))?;
            surface.set_vsync(false)?;
            self.surface = Some(surface);
            window.request_redraw();
            self.window = Some(window);
            Ok(())
        })();
        if let Err(e) = result {
            self.error = Some(e.to_string());
            events.exit();
        }
    }
    fn window_event(&mut self, events: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let mut redraw = true;
        match event {
            WindowEvent::CloseRequested => events.exit(),
            WindowEvent::RedrawRequested => {
                if let Err(e) = self.engine.draw(self.params, self.surface.as_mut()) {
                    self.error = Some(e.to_string());
                    events.exit();
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let p = [position.x, position.y];
                if self.held {
                    match self.drag {
                        0 => self.params.a = ((p[0] - 150.) / 300. * 0.95).clamp(0., 0.95),
                        1 => self.params.k = (0.5 + (p[0] - 660.) / 300. * 5.5).clamp(0.5, 6.),
                        _ => {
                            self.params.angle =
                                (self.drag_start[1] + (p[0] - self.drag_start[0]) * 0.3)
                                    .round()
                                    .clamp(0., 180.) as usize
                        }
                    }
                }
                self.cursor = p;
            }
            WindowEvent::MouseInput {
                button: MouseButton::Left,
                state,
                ..
            } => {
                self.held = state == ElementState::Pressed;
                if self.held {
                    self.drag_start = [self.cursor[0], self.params.angle as f64];
                }
                self.drag = if self.cursor[1] < 100. {
                    if self.cursor[0] < 500. { 0 } else { 1 }
                } else {
                    2
                };
            }
            WindowEvent::KeyboardInput { ref event, .. }
                if event.state == ElementState::Pressed =>
            {
                match event.physical_key {
                    PhysicalKey::Code(KeyCode::Space) => {
                        self.animate = !self.animate;
                        self.last = Instant::now();
                    }
                    PhysicalKey::Code(KeyCode::KeyR) => self.params = Params::default(),
                    _ => {}
                }
            }
            _ => redraw = false,
        }
        if redraw && !matches!(event, WindowEvent::RedrawRequested) {
            if let Some(w) = &self.window {
                w.request_redraw();
            }
        }
    }
    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        if self.animate {
            let now = Instant::now();
            self.params.phase += (now - self.last).as_secs_f64() * 0.8;
            self.last = now;
            if let Some(w) = &self.window {
                w.request_redraw();
            }
            events.set_control_flow(ControlFlow::WaitUntil(now + Duration::from_millis(16)));
        } else {
            events.set_control_flow(ControlFlow::Wait);
        }
    }
}
fn main() -> Result<()> {
    let args = std::env::args().collect::<Vec<_>>();
    let root = PathBuf::from(args.get(1).ok_or("root required")?);
    if args.iter().any(|a| a == "--export") {
        let m = (0..=180).map(matrices).collect::<Result<Vec<_>>>()?;
        std::fs::write(root.join("cameras.json"), serde_json::to_vec(&m)?)?;
        return Ok(());
    }
    let ui = args.iter().any(|a| a == "--window");
    let engine = Engine::new(&root, ui)?;
    if ui {
        let mut app = Gui {
            engine,
            window: None,
            surface: None,
            params: Params::default(),
            cursor: [0.; 2],
            drag_start: [0.; 2],
            held: false,
            drag: 2,
            animate: false,
            last: Instant::now(),
            error: None,
        };
        EventLoop::new()?.run_app(&mut app)?;
        if let Some(e) = app.error {
            return Err(e.into());
        }
        return Ok(());
    }
    let mut engine = engine;
    println!("READY");
    io::stdout().flush()?;
    for line in io::stdin().lock().lines() {
        let text = line?;
        if text == "QUIT" {
            break;
        }
        let v: serde_json::Value = serde_json::from_str(&text)?;
        if let Some(name) = v["snapshot"].as_str() {
            std::fs::write(root.join(name), engine.renderer.readback()?.rgba)?;
            println!("SNAPSHOT");
        } else {
            let p = Params {
                a: v["a"].as_f64().ok_or("a")?,
                k: v["k"].as_f64().ok_or("k")?,
                phase: v["phase"].as_f64().ok_or("phase")?,
                angle: v["angle"].as_u64().ok_or("angle")? as usize,
            };
            println!("{}", engine.draw(p, None)?);
        }
        io::stdout().flush()?;
    }
    Ok(())
}
