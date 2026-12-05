#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
// Scene-specific experiment. The reusable drawing/video API stays in plotq.
use plotq::*;
#[cfg(feature = "diagnostics")]
mod bench;
use std::f64::consts::{FRAC_PI_2, TAU};
use std::path::PathBuf;
#[cfg(feature = "video")]
use std::sync::mpsc;
use std::sync::mpsc::Receiver;

fn app(title: &str, width: u32, height: u32) -> App {
    let face = FontFaceRecord {
        role: FontRole::Primary,
        family: "DejaVu Sans".into(),
        path: "embedded:waves.ttf".into(),
        sha256: "782d8a41f27fc242e988b20fd7e1a8af97b3e4e77d8c938066a9c8b966d98d8f".into(),
        face_index: 0,
        weight: 400,
        license: "Bitstream Vera / DejaVu".into(),
        covers_han: false,
    };
    let manifest = FontManifest::new()
        .with_face_bytes(face, &include_bytes!("../assets/Waves-DejaVuSans.ttf")[..])
        .expect("fixed experiment font metadata");
    App::new(title, width, height).fonts(manifest)
}

const COLORS: [Color; 6] = [
    Color::rgba(58, 131, 137, 255),
    Color::rgba(198, 122, 91, 255),
    Color::rgba(139, 122, 173, 255),
    Color::rgba(161, 155, 74, 255),
    Color::rgba(96, 142, 191, 255),
    Color::rgba(183, 112, 146, 255),
];
const INK: Color = Color::rgba(42, 61, 54, 255);
const GUIDE: Color = Color::rgba(205, 214, 206, 255);

#[derive(Clone)]
struct Wave {
    amplitude: f64,
    frequency: f64,
    phase: f64,
    cosine: bool,
}
impl Wave {
    fn angle(&self, time: f64) -> f64 {
        self.phase + self.frequency * time * 1.4 + if self.cosine { FRAC_PI_2 } else { 0. }
    }
    fn value(&self, time: f64) -> f64 {
        self.amplitude * self.angle(time).sin()
    }
}
#[derive(Clone)]
struct Model {
    waves: Vec<Wave>,
    selected: usize,
    time: f64,
}
impl Default for Model {
    fn default() -> Self {
        Self {
            waves: vec![
                Wave {
                    amplitude: 1.,
                    frequency: 1.,
                    phase: 0.4,
                    cosine: false,
                },
                Wave {
                    amplitude: 0.55,
                    frequency: 2.,
                    phase: 0.,
                    cosine: true,
                },
                Wave {
                    amplitude: 0.3,
                    frequency: 3.,
                    phase: 0.8,
                    cosine: false,
                },
            ],
            selected: 0,
            time: 0.,
        }
    }
}

#[derive(Clone, Copy)]
struct Layout {
    scale: f64,
    offset: [f64; 2],
}
impl Layout {
    fn new(size: [f64; 2]) -> Self {
        let scale = (size[0] / 1600.).min(size[1] / 1000.);
        Self {
            scale,
            offset: [
                (size[0] - 1600. * scale) / 2.,
                (size[1] - 1000. * scale) / 2.,
            ],
        }
    }
    fn at(self, p: [f64; 2]) -> [f64; 2] {
        [
            self.offset[0] + p[0] * self.scale,
            self.offset[1] + p[1] * self.scale,
        ]
    }
    fn from_screen(self, p: [f64; 2]) -> [f64; 2] {
        [
            (p[0] - self.offset[0]) / self.scale,
            (p[1] - self.offset[1]) / self.scale,
        ]
    }
}

struct Drawing {
    borders: PathId,
    axes: PathId,
    circle: LineId,
    vector: PathId,
    projection: LineId,
    curve: LineId,
    components: Vec<LineId>,
    vectors: Vec<PathId>,
    sum: LineId,
    result: PathId,
    result_guide: LineId,
    dots: ScatterId,
    choices: Vec<ScatterId>,
    selected: LineId,
    controls: PathId,
    sine: TextId,
    cosine: TextId,
    omega: TextId,
    slider: ScatterId,
    export: PathId,
}
struct State {
    model: Model,
    drawing: Drawing,
    was_down: bool,
    drag: u8,
    export_job: Option<Receiver<Result<PathBuf, String>>>,
    export_status: i8,
}

fn add_line(ctx: &mut InitCtx<'_>, color: Color, width: f64) -> Result<LineId, AppError> {
    let id = ctx.add_line([], LineStyle::new().color(color).width(width))?;
    ctx.set_space(id, Space::Screen)?;
    Ok(id)
}
fn add_path(ctx: &mut InitCtx<'_>, color: Color, width: f64) -> Result<PathId, AppError> {
    let id = ctx.add_path([], LineStyle::new().color(color).width(width))?;
    ctx.set_space(id, Space::Screen)?;
    Ok(id)
}
fn add_dot(ctx: &mut InitCtx<'_>, color: Color, size: f64) -> Result<ScatterId, AppError> {
    let id = ctx.add_scatter([], ScatterStyle::new().color(color).size(size))?;
    ctx.set_space(id, Space::Screen)?;
    Ok(id)
}
fn label(ctx: &mut InitCtx<'_>, content: &str) -> Result<TextId, AppError> {
    let id = ctx.add_text(
        content,
        [0., 0.],
        TextStyle {
            size: 17.,
            color: INK,
        },
    )?;
    ctx.set_space(id, Space::Screen)?;
    Ok(id)
}
fn setup(ctx: &mut InitCtx<'_>, model: Model) -> Result<State, AppError> {
    let drawing = Drawing {
        borders: add_path(ctx, Color::rgba(221, 226, 218, 255), 1.)?,
        axes: add_path(ctx, GUIDE, 1.2)?,
        circle: add_line(ctx, GUIDE, 1.3)?,
        vector: add_path(ctx, COLORS[0], 2.4)?,
        projection: add_line(ctx, GUIDE, 1.)?,
        curve: add_line(ctx, COLORS[0], 2.6)?,
        components: COLORS
            .iter()
            .map(|c| add_line(ctx, Color::rgba(c.0[0], c.0[1], c.0[2], 110), 1.2))
            .collect::<Result<_, _>>()?,
        vectors: COLORS
            .iter()
            .map(|c| add_path(ctx, *c, 2.4))
            .collect::<Result<_, _>>()?,
        sum: add_line(ctx, INK, 3.)?,
        result: add_path(ctx, INK, 3.)?,
        result_guide: add_line(ctx, GUIDE, 1.)?,
        dots: add_dot(ctx, INK, 7.)?,
        choices: COLORS
            .iter()
            .map(|c| add_dot(ctx, *c, 13.))
            .collect::<Result<_, _>>()?,
        selected: add_line(ctx, INK, 1.2)?,
        controls: add_path(ctx, INK, 1.7)?,
        sine: label(ctx, "sin")?,
        cosine: label(ctx, "cos")?,
        omega: label(ctx, "ω")?,
        slider: add_dot(ctx, INK, 8.)?,
        export: add_path(ctx, INK, 1.8)?,
    };
    Ok(State {
        model,
        drawing,
        was_down: false,
        drag: 0,
        export_job: None,
        export_status: 0,
    })
}
fn segment(path: &mut Vec<PathCommand>, layout: Layout, a: [f64; 2], b: [f64; 2]) {
    path.push(PathCommand::MoveTo(layout.at(a)));
    path.push(PathCommand::LineTo(layout.at(b)));
}
fn arrow(path: &mut Vec<PathCommand>, layout: Layout, a: [f64; 2], b: [f64; 2]) {
    segment(path, layout, a, b);
    let theta = (b[1] - a[1]).atan2(b[0] - a[0]);
    for delta in [-0.48, 0.48] {
        segment(
            path,
            layout,
            b,
            [
                b[0] - 10. * (theta + delta).cos(),
                b[1] - 10. * (theta + delta).sin(),
            ],
        );
    }
}
fn circle(layout: Layout, center: [f64; 2], radius: f64) -> Vec<[f64; 2]> {
    (0..=120)
        .map(|i| {
            let angle = TAU * f64::from(i) / 120.;
            layout.at([
                center[0] + radius * angle.cos(),
                center[1] + radius * angle.sin(),
            ])
        })
        .collect()
}
fn paint(
    ctx: &mut FrameCtx<'_>,
    model: &Model,
    d: &Drawing,
    export_status: i8,
) -> Result<(), AppError> {
    let layout = Layout::new(ctx.viewport_size());
    let mut borders = Vec::new();
    for [a, b] in [
        [[48., 105.], [1552., 105.]],
        [[48., 520.], [1552., 520.]],
        [[48., 945.], [1552., 945.]],
    ] {
        segment(&mut borders, layout, a, b);
    }
    ctx.set_path(d.borders, &borders)?;
    let mut axes = Vec::new();
    for cy in [310., 735.] {
        for (a, b) in [
            ([115., cy], [560., cy]),
            ([330., cy + 160.], [330., cy - 160.]),
            ([730., cy], [1490., cy]),
            ([750., cy + 160.], [750., cy - 160.]),
        ] {
            arrow(&mut axes, layout, a, b);
        }
    }
    ctx.set_path(d.axes, &axes)?;
    let wave = &model.waves[model.selected];
    let angle = wave.angle(model.time);
    let radius = wave.amplitude * 105.;
    let tip = [330. + radius * angle.cos(), 310. - radius * angle.sin()];
    ctx.set_line(d.circle, &circle(layout, [330., 310.], radius))?;
    let mut vector = Vec::new();
    arrow(&mut vector, layout, [330., 310.], tip);
    ctx.set_path(d.vector, &vector)?;
    ctx.set_color(d.vector, COLORS[model.selected])?;
    ctx.set_line(d.projection, &[layout.at(tip), layout.at([750., tip[1]])])?;
    let curve: Vec<_> = (0..=600)
        .map(|i| {
            layout.at([
                750. + f64::from(i) * 1.15,
                310. - 105. * wave.value(model.time - f64::from(i) / 600. * 9.),
            ])
        })
        .collect();
    ctx.set_line(d.curve, &curve)?;
    ctx.set_color(d.curve, COLORS[model.selected])?;
    let scale = 155.
        / model
            .waves
            .iter()
            .map(|w| w.amplitude)
            .sum::<f64>()
            .max(1.5);
    let mut end = [330., 735.];
    for i in 0..6 {
        let visible = i < model.waves.len();
        ctx.set_visible(d.components[i], visible)?;
        ctx.set_visible(d.vectors[i], visible)?;
        ctx.set_visible(d.choices[i], visible)?;
        if !visible {
            continue;
        }
        let w = &model.waves[i];
        let next = [
            end[0] + scale * w.amplitude * w.angle(model.time).cos(),
            end[1] - scale * w.value(model.time),
        ];
        let mut path = Vec::new();
        arrow(&mut path, layout, end, next);
        ctx.set_path(d.vectors[i], &path)?;
        end = next;
        let curve: Vec<_> = (0..=600)
            .map(|j| {
                layout.at([
                    750. + f64::from(j) * 1.15,
                    735. - scale * w.value(model.time - f64::from(j) / 600. * 9.),
                ])
            })
            .collect();
        ctx.set_line(d.components[i], &curve)?;
        ctx.set_scatter(d.choices[i], &[layout.at([330. + i as f64 * 38., 58.])])?;
    }
    let mut result = Vec::new();
    arrow(&mut result, layout, [330., 735.], end);
    ctx.set_path(d.result, &result)?;
    ctx.set_line(d.result_guide, &[layout.at(end), layout.at([750., end[1]])])?;
    let sum: Vec<_> = (0..=600)
        .map(|i| {
            layout.at([
                750. + f64::from(i) * 1.15,
                735. - scale
                    * model
                        .waves
                        .iter()
                        .map(|w| w.value(model.time - f64::from(i) / 600. * 9.))
                        .sum::<f64>(),
            ])
        })
        .collect();
    ctx.set_line(d.sum, &sum)?;
    ctx.set_scatter(
        d.dots,
        &[
            layout.at(tip),
            layout.at([750., tip[1]]),
            layout.at(end),
            layout.at([750., end[1]]),
        ],
    )?;
    ctx.set_line(
        d.selected,
        &circle(layout, [330. + model.selected as f64 * 38., 58.], 12.),
    )?;
    let mut controls = Vec::new();
    segment(&mut controls, layout, [125., 58.], [145., 58.]);
    segment(&mut controls, layout, [135., 48.], [135., 68.]);
    segment(&mut controls, layout, [185., 58.], [205., 58.]);
    segment(&mut controls, layout, [950., 59.], [1120., 59.]);
    let selected_x = if wave.cosine { 832. } else { 762. };
    segment(
        &mut controls,
        layout,
        [selected_x - 5., 78.],
        [selected_x + 30., 78.],
    );
    ctx.set_path(d.controls, &controls)?;
    ctx.set_position(d.sine, layout.at([762., 65.]))?;
    ctx.set_position(d.cosine, layout.at([832., 65.]))?;
    ctx.set_position(d.omega, layout.at([914., 65.]))?;
    ctx.set_color(d.sine, if wave.cosine { GUIDE } else { INK })?;
    ctx.set_color(d.cosine, if wave.cosine { INK } else { GUIDE })?;
    ctx.set_scatter(
        d.slider,
        &[layout.at([950. + (wave.frequency - 0.25) / 3.75 * 170., 59.])],
    )?;
    #[cfg(not(feature = "video"))]
    let export = Vec::new();
    #[cfg(feature = "video")]
    let export = {
        let mut export = Vec::new();
        arrow(&mut export, layout, [1460., 42.], [1460., 66.]);
        segment(&mut export, layout, [1447., 69.], [1447., 77.]);
        segment(&mut export, layout, [1447., 77.], [1473., 77.]);
        segment(&mut export, layout, [1473., 77.], [1473., 69.]);
        export
    };
    ctx.set_path(d.export, &export)?;
    ctx.set_color(
        d.export,
        match export_status {
            -1 => Color::RED,
            1 => GUIDE,
            2 => COLORS[0],
            _ => INK,
        },
    )?;
    Ok(())
}

impl State {
    fn update(&mut self, ctx: &mut FrameCtx<'_>) -> Result<(), AppError> {
        let down = ctx.mouse_down(MouseButton::Left);
        let layout = Layout::new(ctx.viewport_size());
        if let Some(position) = ctx.mouse_pos(Space::Screen) {
            let p = layout.from_screen(position);
            if down && !self.was_down {
                self.drag = 0;
                if p[1] < 95. {
                    if (p[0] - 135.).abs() < 24. && self.model.waves.len() < 6 {
                        let n = self.model.waves.len();
                        self.model.waves.push(Wave {
                            amplitude: 0.5,
                            frequency: (n + 1) as f64 * 0.5,
                            phase: 0.,
                            cosine: false,
                        });
                        self.model.selected = n;
                    } else if (p[0] - 195.).abs() < 24. && self.model.waves.len() > 1 {
                        self.model.waves.remove(self.model.selected);
                        self.model.selected = self.model.selected.min(self.model.waves.len() - 1);
                    } else if (p[0] - 777.).abs() < 30. {
                        self.model.waves[self.model.selected].cosine = false;
                    } else if (p[0] - 847.).abs() < 30. {
                        self.model.waves[self.model.selected].cosine = true;
                    } else if (940. ..=1130.).contains(&p[0]) {
                        self.drag = 2;
                    } else if (p[0] - 1460.).abs() < 30. {
                        self.start_export();
                    } else {
                        for i in 0..self.model.waves.len() {
                            if (p[0] - 330. - i as f64 * 38.).abs() < 17. {
                                self.model.selected = i;
                            }
                        }
                    }
                } else if (p[0] - 330.).hypot(p[1] - 310.) < 190. {
                    self.drag = 1;
                } else if (p[1] - 735.).abs() < 180. && (115. ..560.).contains(&p[0]) {
                    let scale = 155.
                        / self
                            .model
                            .waves
                            .iter()
                            .map(|w| w.amplitude)
                            .sum::<f64>()
                            .max(1.5);
                    let mut start = [330., 735.];
                    let mut best = 26.;
                    for (i, wave) in self.model.waves.iter().enumerate() {
                        start = [
                            start[0] + scale * wave.amplitude * wave.angle(self.model.time).cos(),
                            start[1] - scale * wave.value(self.model.time),
                        ];
                        let distance = (p[0] - start[0]).hypot(p[1] - start[1]);
                        if distance < best {
                            best = distance;
                            self.model.selected = i;
                        }
                    }
                }
            }
            if down && self.drag == 1 {
                let wave = &mut self.model.waves[self.model.selected];
                let dx = p[0] - 330.;
                let dy = 310. - p[1];
                wave.amplitude = (dx.hypot(dy) / 105.).clamp(0.05, 1.5);
                wave.phase = dy.atan2(dx)
                    - wave.frequency * self.model.time * 1.4
                    - if wave.cosine { FRAC_PI_2 } else { 0. };
            } else if down && self.drag == 2 {
                let wave = &mut self.model.waves[self.model.selected];
                let angle = wave.angle(self.model.time);
                wave.frequency =
                    (0.25 + (p[0] - 950.).clamp(0., 170.) / 170. * 3.75).clamp(0.25, 4.);
                wave.phase = angle
                    - wave.frequency * self.model.time * 1.4
                    - if wave.cosine { FRAC_PI_2 } else { 0. };
            }
        }
        if !down {
            self.model.time += f64::from(ctx.dt()).min(0.1);
            self.drag = 0;
        }
        self.was_down = down;
        if let Some(job) = &self.export_job {
            if let Ok(result) = job.try_recv() {
                self.export_status = if result.is_ok() { 2 } else { -1 };
                if let Err(error) = result {
                    eprintln!("{error}");
                }
                self.export_job = None;
            }
        }
        paint(ctx, &self.model, &self.drawing, self.export_status)
    }
    fn start_export(&mut self) {
        #[cfg(feature = "video")]
        if self.export_job.is_none() {
            let model = self.model.clone();
            let (tx, rx) = mpsc::channel();
            self.export_job = Some(rx);
            self.export_status = 1;
            std::thread::spawn(move || {
                let result = export_path().and_then(|path| export_video(model, path));
                let _ = tx.send(result.map_err(|e| e.to_string()));
            });
        }
    }
}

#[cfg(feature = "video")]
fn export_path() -> Result<PathBuf, AppError> {
    let executable = std::env::current_exe().map_err(|e| AppError::new(e.to_string()))?;
    let directory = executable
        .parent()
        .ok_or_else(|| AppError::new("missing executable directory"))?
        .join("exports");
    std::fs::create_dir_all(&directory).map_err(|e| AppError::new(e.to_string()))?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| AppError::new(e.to_string()))?;
    Ok(directory.join(format!("waves-{}.mp4", stamp.as_millis())))
}

#[cfg(feature = "video")]
fn export_video(mut model: Model, path: PathBuf) -> Result<PathBuf, AppError> {
    let size = [1280, 800];
    let (mut canvas, state) = app("", size[0], size[1])
        .background(Color::rgba(253, 253, 250, 255))
        .offscreen(|ctx| setup(ctx, model.clone()))?;
    let mut video = VideoWriter::new(
        &path,
        VideoOptions {
            size,
            ..Default::default()
        },
    )?;
    let start = model.time;
    for frame in 0..600 {
        model.time = start + f64::from(frame) / 60.;
        canvas.update(1. / 60., |ctx| paint(ctx, &model, &state.drawing, 0))?;
        canvas.render()?;
        video.capture(&canvas)?;
    }
    video.finish()?;
    Ok(path)
}

use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub struct WebExperiment {
    runtime: Box<dyn WebRuntimeControl>,
}
#[wasm_bindgen]
impl WebExperiment {
    pub fn frame(&mut self, now: f64) -> Result<(), JsValue> {
        self.runtime.on_frame(now).map_err(|e| JsValue::from_str(&e.to_string()))
    }
    pub fn resize(&mut self, width: u32, height: u32, dpr: f64) -> Result<(), JsValue> {
        self.runtime.resize(width, height, dpr).map_err(|e| JsValue::from_str(&e.to_string()))
    }
    pub fn frames(&self) -> u64 { self.runtime.frame_presented() }
}
#[wasm_bindgen]
pub async fn start(canvas: web_sys::HtmlCanvasElement) -> Result<WebExperiment, JsValue> {
    std::panic::set_hook(Box::new(|panic| {
        web_sys::console::error_1(&JsValue::from_str(&panic.to_string()));
    }));
    let runtime = app("PlotQ · Waves", 1280, 800)
        .background(Color::rgba(253, 253, 250, 255))
        .run_on_canvas(canvas, |ctx| setup(ctx, Model::default()), State::update)
        .await.map_err(|e| JsValue::from_str(&e.to_string()))?;
    Ok(WebExperiment { runtime })
}
