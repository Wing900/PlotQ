//! CPU chart assembly shared by the interactive host's events.
use matplotlib_gx_core::{
    model::{Line2D, LineData, LineId, LineStyle},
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
            x: [0., 10.],
            y: [-1., 1.],
            phase: 0.,
            plot: (100., 80., 600., 420.),
        })
    }

    pub fn rebuild(&mut self, width: u32, height: u32) -> Result<()> {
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
                axis_name: "Time".into(),
                title: "GX interactive chart".into(),
            },
            AxisText {
                axis_name: "Amplitude".into(),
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
        let (l, b, w, h) = self.plot;
        for wave in 0..3 {
            paths.push(
                (0..2048)
                    .map(|i| {
                        let t = i as f64 / 2047.;
                        let x = self.x[0] + t * (self.x[1] - self.x[0]);
                        let y = 0.8 * (x + self.phase + wave as f64 * 0.7).sin();
                        if y < self.y[0] || y > self.y[1] {
                            [f64::NAN, f64::NAN]
                        } else {
                            [l + t * w, b + (y - self.y[0]) / (self.y[1] - self.y[0]) * h]
                        }
                    })
                    .collect(),
            );
        }
        let axis_count = paths.len() - 3;
        let next = paths
            .into_iter()
            .enumerate()
            .map(|(i, p)| {
                Line2D::new(
                    LineId::new(i as u64 + 1),
                    LineData::from_points(p),
                    LineStyle {
                        color: if i < axis_count {
                            [0., 0., 0., 1.]
                        } else {
                            [
                                [0.1, 0.3, 0.8, 1.],
                                [0.9, 0.3, 0.1, 1.],
                                [0.1, 0.6, 0.3, 1.],
                            ][i - axis_count]
                        },
                        width_points: 1.,
                        visible: true,
                    },
                )
            })
            .collect::<std::result::Result<Vec<_>, _>>()?;
        self.lines.truncate(next.len());
        for (index, line) in next.into_iter().enumerate() {
            if let Some(resident) = self.lines.get_mut(index) {
                let update =
                    matplotlib_gx_core::model::LineUpdate::new(resident.revisions().commit)
                        .with_data(LineData::from_points(line.data().points().to_vec()))
                        .with_style(line.style());
                resident.commit(update)?;
            } else {
                self.lines.push(line);
            }
        }
        Ok(())
    }
}
