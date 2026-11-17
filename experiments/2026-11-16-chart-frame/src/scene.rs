//! CPU chart assembly shared by the interactive host's events.
use matplotlib_gx_core::{
    model::{Line2D, LineData, LineId, LineStyle, LineUpdate},
    render::chart::{ChartTextAdapter, ChartTextStyle, ChartTextStyles},
    render::primitives::text::TextBatchRequest,
    solve::axes::layout::{
        ServiceMeasurer,
        assembly::{ChartLayoutSolver, ChartRequest, TickStepHint},
        axis_work::AxisText,
    },
    solve::axes::*,
    solve::{AxisRange, OffsetMode},
    text::*,
};
pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub struct Scene {
    pub service: TextService,
    solver: ChartLayoutSolver,
    adapter: ChartTextAdapter,
    pub lines: Vec<Line2D>,
    pub text: Option<TextBatchRequest>,
    pub x: [f64; 2],
    pub y: [f64; 2],
    pub phase: f64,
    pub plot: (f64, f64, f64, f64),
    /// Display-pixel rectangle the data maps into, kept in step with the
    /// renderer's `LineView` so pan and zoom stay on the same axes.
    pub viewport: (f64, f64, f64, f64),
    axis_count: usize,
    pub curve_count: usize,
    pub points_per_curve: usize,
}

impl Scene {
    pub fn new() -> Result<Self> {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let manifest = FontManifest::new().with_face(FontFaceRecord {
            role: FontRole::Primary,
            family: "DejaVu Sans".into(),
            path: root.join("tests/fixtures/gx-t1-text/DejaVuSans.ttf"),
            sha256: "3fdf69cabf06049ea70a00b5919340e2ce1e6d02b0cc3c4b44fb6801bd1e0d22".into(),
            face_index: 0,
            weight: 400,
            license: "DejaVu Fonts License".into(),
            covers_han: false,
        })?;
        Ok(Self {
            service: TextService::new(&manifest, TextLimits::default())?,
            solver: ChartLayoutSolver::new(),
            adapter: ChartTextAdapter::new(),
            lines: Vec::new(),
            text: None,
            x: [-1.6, 1.6],
            y: [-1.6, 1.6],
            viewport: (0., 0., 1., 1.),
            phase: 0.,
            plot: (100., 80., 600., 420.),
            axis_count: 0,
            curve_count: workload_size("GX_CURVES", 24, 2, 4096)?,
            points_per_curve: workload_size("GX_POINTS", 1200, 2, 1_000_000)?,
        })
    }

    pub fn rebuild_layout(&mut self, width: u32, height: u32) -> Result<()> {
        let style = TextStyle {
            font_size_pt: 10.,
            dpi: 100.,
            weight: 400,
            italic: false,
            wrap: TextWrap::None,
        };
        let config = AxisConfig {
            nbins: 5,
            tick: TickStyle {
                length_pt: 3.5,
                width_pt: 0.8,
                pad_pt: 3.5,
                direction: TickDirection::Out,
            },
            label: LabelStyle {
                font_size_pt: 10.,
                unicode_minus: true,
                offset_mode: OffsetMode::Auto,
                scientific: true,
                power_limits: (-5, 6),
                offset_threshold: 4,
            },
        };
        let axes = AxesRequest::new(
            Canvas::new(width, height, 100.)?,
            AxesRect::new(60., 50., width as f64 - 100., height as f64 - 100.)?,
            AxisRange::new(self.x[0], self.x[1])?,
            AxisRange::new(self.y[0], self.y[1])?,
            config,
            config,
        )?;
        let request = ChartRequest::new(
            axes,
            AxisText {
                axis_name: "velocity".into(),
                title: "Damped driven oscillator: phase portrait over initial phases".into(),
            },
            AxisText {
                axis_name: "position".into(),
                title: "".into(),
            },
            YLabelSide::Left,
        );
        let layout = self.solver.layout(
            &request,
            &mut ServiceMeasurer::new(&mut self.service, style),
            TickStepHint::NONE,
        )?;
        self.plot = layout.plot_rect();
        let (l, b, w, h) = self.plot;
        self.viewport = (l, b, w, h);
        let ts = ChartTextStyle {
            text: style,
            color: [0, 0, 0, 255],
        };
        self.text = Some(self.adapter.prepare(
            &layout,
            &mut self.service,
            ChartTextStyles {
                tick: ts,
                axis_name: ts,
                title: ts,
            },
            width,
            height,
        )?);
        let spines = layout.spines();
        let mut paths = Vec::new();
        for spine in [spines.bottom(), spines.top(), spines.left(), spines.right()] {
            let s = spine.segment();
            paths.push(vec![
                [s.start().x_px(), s.start().y_px()],
                [s.end().x_px(), s.end().y_px()],
            ]);
        }
        for axis in [layout.x_axis(), layout.y_axis()] {
            for tick in axis.ticks() {
                if let Some(s) = tick.segment() {
                    paths.push(vec![
                        [s.start().x_px(), s.start().y_px()],
                        [s.end().x_px(), s.end().y_px()],
                    ]);
                }
            }
        }
        self.axis_count = paths.len();
        for (index, points) in paths.into_iter().enumerate() {
            self.update_line(index, points, [0., 0., 0., 1.])?;
        }
        Ok(())
    }

    /// Update animated data without invalidating furniture or shaped labels.
    pub fn update_curves(&mut self) -> Result<()> {
        // The curves draw in display pixels, matching the LineView the host
        // builds from `viewport`; a NaN is the only way to break a stroke.
        let (vl, vb, vw, vh) = self.viewport;
        let to_display = |x: f64, y: f64| {
            [
                vl + (x - self.x[0]) / (self.x[1] - self.x[0]) * vw,
                vb + (y - self.y[0]) / (self.y[1] - self.y[0]) * vh,
            ]
        };
        let in_view = |y: f64| y >= self.y[0].min(self.y[1]) && y <= self.y[0].max(self.y[1]);

        // A damped driven oscillator sampled as a family of initial phases:
        // each curve is one solution, so the picture reads as a phase portrait
        // of the transient settling onto the same limit cycle.
        let omega = 1.0 + self.phase * 0.15;
        let damping = 0.18;
        // The forcing is constant during this frame's integration.
        let forcing = (omega * self.phase).cos();
        let mut curves = Vec::with_capacity(self.curve_count);
        for curve in 0..self.curve_count {
            let k = curve as f64 / (self.curve_count - 1) as f64;
            let phi = k * std::f64::consts::TAU;
            let (mut x, mut v) = (0.0, phi.sin() * 2.4);
            let dt = 0.02;
            curves.push(
                (0..self.points_per_curve)
                    .map(|_| {
                        let accel = forcing - 2.0 * damping * v - x;
                        v += accel * dt;
                        x += v * dt;
                        if in_view(x) {
                            to_display(v * 0.35, x)
                        } else {
                            [f64::NAN, f64::NAN]
                        }
                    })
                    .collect(),
            );
        }
        for (curve, points) in curves.into_iter().enumerate() {
            let hue = curve as f64 / self.curve_count as f64 * 6.0 + self.phase * 0.15;
            let channel = |offset: f64| (0.5 + 0.5 * (hue + offset).sin()).clamp(0.0, 1.0) as f32;
            self.update_line(
                self.axis_count + curve,
                points,
                [channel(0.0), channel(2.1), channel(4.2), 0.85],
            )?;
        }
        self.lines.truncate(self.axis_count + self.curve_count);
        Ok(())
    }

    fn update_line(&mut self, index: usize, points: Vec<[f64; 2]>, color: [f32; 4]) -> Result<()> {
        let data = LineData::from_points(points);
        let style = LineStyle {
            color,
            width_points: 1.,
            visible: true,
        };
        if let Some(resident) = self.lines.get_mut(index) {
            resident.commit(
                LineUpdate::new(resident.revisions().commit)
                    .with_data(data)
                    .with_style(style),
            )?;
        } else {
            self.lines
                .push(Line2D::new(LineId::new(index as u64 + 1), data, style)?);
        }
        Ok(())
    }
}

fn workload_size(name: &str, default: usize, minimum: usize, maximum: usize) -> Result<usize> {
    let value = match std::env::var(name) {
        Ok(value) => value.parse::<usize>()?,
        Err(std::env::VarError::NotPresent) => default,
        Err(error) => return Err(error.into()),
    };
    if !(minimum..=maximum).contains(&value) {
        return Err(format!("{name} must be in {minimum}..={maximum}").into());
    }
    Ok(value)
}
