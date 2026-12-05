//! Independent teaching experiment. All apparatus and physics remain outside the engine.
mod physics;
use plotq::*;
use physics::{DT, Simulation, Status};
use sha2::{Digest, Sha256};

const INK: Color = Color::rgba(41, 44, 48, 255);
const GRAY: Color = Color::rgba(150, 156, 159, 255);
const PALE: Color = Color::rgba(210, 217, 220, 255);
const RED: Color = Color::rgba(167, 71, 60, 255);
const BLUE: Color = Color::rgba(85, 113, 130, 255);

fn page(p: [f64; 2]) -> [f64; 2] {
    [p[0], -p[1]]
}
fn screen(p: [f64; 2]) -> [f64; 2] {
    [100. + p[0] * 850., 620. - p[1] * 850.]
}
fn rect(x: f64, y: f64, w: f64, h: f64) -> Vec<[f64; 2]> {
    vec![
        page([x, y]),
        page([x + w, y]),
        page([x + w, y + h]),
        page([x, y + h]),
    ]
}
fn circle(p: [f64; 2], radius: f64) -> Vec<[f64; 2]> {
    (0..=32)
        .map(|i| {
            let a = i as f64 * std::f64::consts::TAU / 32.;
            page([p[0] + a.cos() * radius, p[1] + a.sin() * radius])
        })
        .collect()
}
fn line(
    ctx: &mut InitCtx<'_>,
    pts: &[[f64; 2]],
    color: Color,
    width: f64,
) -> Result<LineId, AppError> {
    ctx.add_line(
        pts.iter().copied().map(page).collect::<Vec<_>>(),
        LineStyle::new().width(width).color(color),
    )
}
fn label(
    ctx: &mut InitCtx<'_>,
    text: &str,
    at: [f64; 2],
    size: f64,
    color: Color,
) -> Result<TextId, AppError> {
    let id = ctx.add_text(text, page(at), TextStyle { size, color })?;
    ctx.set_z_index(id, 20)?;
    Ok(id)
}
fn fill(ctx: &mut InitCtx<'_>, color: Color, z: i32) -> Result<FillId, AppError> {
    let id = ctx.add_fill(rect(0., 0., 1., 1.), FillStyle { color })?;
    ctx.set_z_index(id, z)?;
    Ok(id)
}
fn set_line(ctx: &mut FrameCtx<'_>, id: LineId, pts: &[[f64; 2]]) -> Result<(), AppError> {
    ctx.set_line(id, &pts.iter().copied().map(page).collect::<Vec<_>>())
}
fn arrow(
    ctx: &mut FrameCtx<'_>,
    ids: [LineId; 2],
    start: [f64; 2],
    delta: [f64; 2],
) -> Result<(), AppError> {
    let length = delta[0].hypot(delta[1]);
    for id in ids {
        ctx.set_visible(id, length > 0.01)?;
    }
    if length <= 0.01 {
        return Ok(());
    }
    let end = [start[0] + delta[0], start[1] + delta[1]];
    let d = [delta[0] / length, delta[1] / length];
    set_line(ctx, ids[0], &[start, end])?;
    set_line(
        ctx,
        ids[1],
        &[
            [
                end[0] - d[0] * 7. - d[1] * 3.,
                end[1] - d[1] * 7. + d[0] * 3.,
            ],
            end,
            [
                end[0] - d[0] * 7. + d[1] * 3.,
                end[1] - d[1] * 7. - d[0] * 3.,
            ],
        ],
    )
}

#[derive(Clone, Copy)]
enum Drag {
    Aim,
    Electric,
    Magnet,
    Target,
    Speed,
    Voltage,
    Magnetic,
}
struct Apparatus {
    magnet: FillId,
    poles: Vec<(LineId, ScatterId, LineId)>,
    plates: [FillId; 2],
    plate_edges: [LineId; 2],
    electric_arrows: Vec<[LineId; 2]>,
    signs: [TextId; 2],
    target: LineId,
    target_center: LineId,
    target_rings: [LineId; 2],
    source: FillId,
    nozzle: LineId,
    aim: [LineId; 2],
    parameter_text: [TextId; 4],
    slider_knobs: [ScatterId; 3],
}
struct Lab {
    sim: Simulation,
    apparatus: Apparatus,
    particle: ScatterId,
    halo: ScatterId,
    trail: LineId,
    velocity: [LineId; 2],
    force: [LineId; 2],
    vector_labels: [TextId; 2],
    graphs: [LineId; 2],
    graph_ticks: Vec<TextId>,
    dots: [ScatterId; 2],
    status: TextId,
    readout: TextId,
    play: TextId,
    previous: [bool; 5],
    drag: Option<Drag>,
    accumulator: f64,
    dirty: bool,
}
impl Lab {
    fn setup(ctx: &mut InitCtx<'_>) -> Result<Self, AppError> {
        label(ctx, "带电粒子的偏转", [90., 78.], 31., INK)?;
        label(ctx, "电场加速 · 磁场偏转", [90., 108.], 14., GRAY)?;
        line(ctx, &[[90., 128.], [1350., 128.]], PALE, 0.8)?;
        label(ctx, "重置", [1240., 80.], 17., INK)?;
        label(ctx, "电场", [350., 167.], 18., INK)?;
        label(ctx, "磁场", [743., 167.], 18., INK)?;
        label(ctx, "探测屏", [1110., 167.], 18., INK)?;
        label(ctx, "粒子源", [115., 411.], 14., GRAY)?;
        label(ctx, "I   速度", [120., 685.], 17., INK)?;
        label(ctx, "II   动能", [800., 685.], 17., INK)?;
        let mut graph_ticks = Vec::new();
        for (left, unit, ticks) in [
            (120., "km/s", ["0", "200", "400"]),
            (800., "eV", ["0", "600", "1200"]),
        ] {
            label(ctx, unit, [left, 709.], 12., GRAY)?;
            line(
                ctx,
                &[[left, 720.], [left, 811.], [left + 490., 811.]],
                GRAY,
                0.8,
            )?;
            for i in 0..3 {
                let y = 811. - i as f64 * 45.;
                graph_ticks.push(label(ctx, ticks[i], [left - 38., y + 4.], 11., GRAY)?);
                if i > 0 {
                    line(
                        ctx,
                        &[[left, y], [left + 490., y]],
                        Color::rgba(235, 238, 239, 255),
                        0.6,
                    )?;
                }
            }
            for i in [0, 4, 8, 12, 16] {
                let x = left + i as f64 / 16. * 490.;
                line(ctx, &[[x, 811.], [x, 816.]], GRAY, 0.7)?;
                label(ctx, &format!("{i}"), [x - 3., 833.], 12., GRAY)?;
            }
            label(ctx, "t / μs", [left + 462., 852.], 13., GRAY)?;
        }
        label(
            ctx,
            "拖动方向 / 场区 / 靶心    空格 发射或暂停    R 重置    Q 电荷反号    B 磁场反向",
            [120., 882.],
            13.,
            GRAY,
        )?;
        let magnet = fill(ctx, Color::rgba(247, 249, 249, 255), -10)?;
        let mut poles = Vec::new();
        for _ in 0..48 {
            let ring = line(ctx, &[], Color::rgba(188, 199, 204, 255), 0.8)?;
            let dot = ctx.add_scatter(
                [],
                ScatterStyle::new()
                    .size(2.4)
                    .color(Color::rgba(174, 185, 189, 255)),
            )?;
            let cross = line(ctx, &[], Color::rgba(188, 199, 204, 255), 0.8)?;
            poles.push((ring, dot, cross));
        }
        let plates = [
            fill(ctx, Color::rgba(184, 194, 200, 255), 2)?,
            fill(ctx, Color::rgba(184, 194, 200, 255), 2)?,
        ];
        let plate_edges = [line(ctx, &[], INK, 0.8)?, line(ctx, &[], INK, 0.8)?];
        for id in plate_edges {
            ctx.set_z_index(id, 3)?;
        }
        let mut electric_arrows = Vec::new();
        for _ in 0..4 {
            electric_arrows.push([line(ctx, &[], PALE, 0.8)?, line(ctx, &[], PALE, 0.8)?]);
        }
        let source = fill(ctx, Color::rgba(232, 235, 236, 255), 1)?;
        let nozzle = line(ctx, &[], BLUE, 1.)?;
        let aim = [line(ctx, &[], GRAY, 1.)?, line(ctx, &[], GRAY, 1.)?];
        let parameter_text = [
            label(ctx, "", [120., 614.], 16., INK)?,
            label(ctx, "", [390., 614.], 16., INK)?,
            label(ctx, "", [675., 614.], 16., INK)?,
            label(ctx, "", [970., 614.], 16., INK)?,
        ];
        let mut slider_knobs = Vec::new();
        for x in [120., 390., 675.] {
            line(ctx, &[[x, 638.], [x + 175., 638.]], PALE, 2.)?;
            slider_knobs.push(ctx.add_scatter([], ScatterStyle::new().size(7.).color(INK))?);
        }
        let apparatus = Apparatus {
            magnet,
            poles,
            plates,
            plate_edges,
            electric_arrows,
            source,
            nozzle,
            aim,
            parameter_text,
            signs: [
                label(ctx, "", [0., 0.], 18., INK)?,
                label(ctx, "", [0., 0.], 18., INK)?,
            ],
            target: line(ctx, &[], BLUE, 2.5)?,
            target_center: line(ctx, &[], RED, 4.)?,
            target_rings: [
                line(ctx, &[], Color::rgba(216, 194, 189, 255), 0.9)?,
                line(ctx, &[], RED, 0.9)?,
            ],
            slider_knobs: slider_knobs
                .try_into()
                .map_err(|_| AppError::new("slider count"))?,
        };
        let particle = ctx.add_scatter([], ScatterStyle::new().size(8.).color(RED))?;
        let halo = ctx.add_scatter(
            [],
            ScatterStyle::new()
                .size(17.)
                .color(Color::rgba(167, 71, 60, 30)),
        )?;
        ctx.set_z_index(particle, 9)?;
        ctx.set_z_index(halo, 8)?;
        let trail = line(ctx, &[], RED, 1.7)?;
        ctx.set_z_index(trail, 7)?;
        let graphs = [line(ctx, &[], RED, 1.5)?, line(ctx, &[], BLUE, 1.5)?];
        let dots = [
            ctx.add_scatter([], ScatterStyle::new().size(4.).color(RED))?,
            ctx.add_scatter([], ScatterStyle::new().size(4.).color(BLUE))?,
        ];
        Ok(Self {
            sim: Simulation::new(),
            apparatus,
            particle,
            halo,
            trail,
            velocity: [line(ctx, &[], BLUE, 1.3)?, line(ctx, &[], BLUE, 1.3)?],
            force: [line(ctx, &[], RED, 1.1)?, line(ctx, &[], RED, 1.1)?],
            vector_labels: [
                label(ctx, "v", [0., 0.], 15., BLUE)?,
                label(ctx, "F", [0., 0.], 15., RED)?,
            ],
            graphs,
            graph_ticks,
            dots,
            status: label(ctx, "准备发射", [1150., 365.], 17., GRAY)?,
            readout: label(ctx, "", [900., 108.], 13., GRAY)?,
            play: label(ctx, "发射", [1120., 80.], 17., RED)?,
            previous: [false; 5],
            drag: None,
            accumulator: 0.,
            dirty: true,
        })
    }
    fn apparatus(&mut self, ctx: &mut FrameCtx<'_>) -> Result<(), AppError> {
        let a = &self.apparatus;
        let s = &self.sim.settings;
        let left = screen([s.magnetic_x - 0.215, 0.52]);
        ctx.set_fill(a.magnet, &rect(left[0], left[1], 365.5, 399.5))?;
        for (i, &(ring, dot, cross)) in a.poles.iter().enumerate() {
            let p = [
                left[0] + 25. + (i % 6) as f64 * 62.,
                left[1] + 27. + (i / 6) as f64 * 47.,
            ];
            ctx.set_line(ring, &circle(p, 5.5))?;
            ctx.set_scatter(dot, &[page(p)])?;
            set_line(
                ctx,
                cross,
                &[
                    [p[0] - 3.5, p[1] - 3.5],
                    [p[0] + 3.5, p[1] + 3.5],
                    [p[0], p[1]],
                    [p[0] - 3.5, p[1] + 3.5],
                    [p[0] + 3.5, p[1] - 3.5],
                ],
            )?;
            ctx.set_visible(ring, s.magnetic > 0.)?;
            ctx.set_visible(dot, s.magnetic > 0.)?;
            ctx.set_visible(cross, s.magnetic < 0.)?;
        }
        for (i, y) in [0.4, 0.2].iter().enumerate() {
            let p = screen([s.electric_x - 0.08, *y]);
            ctx.set_fill(
                a.plates[i],
                &rect(p[0], p[1] - if i == 0 { 10. } else { 0. }, 136., 10.),
            )?;
            set_line(ctx, a.plate_edges[i], &[[p[0], p[1]], [p[0] + 136., p[1]]])?;
            let sign = if (s.voltage >= 0.) == (i == 1) {
                "+"
            } else {
                "−"
            };
            ctx.set_text(a.signs[i], if s.voltage == 0. { "0" } else { sign })?;
            ctx.set_position(
                a.signs[i],
                page([p[0] + 62., p[1] + if i == 0 { -14. } else { 29. }]),
            )?;
        }
        for (i, &ids) in a.electric_arrows.iter().enumerate() {
            let x = 100. + s.electric_x * 850. - 50. + i as f64 * 33.;
            let start = [x, if s.voltage >= 0. { 425. } else { 307. }];
            arrow(
                ctx,
                ids,
                start,
                [
                    0.,
                    if s.voltage == 0. {
                        0.
                    } else {
                        -118. * s.voltage.signum()
                    },
                ],
            )?;
        }
        let target = screen([1.16, s.target_y]);
        set_line(ctx, a.target, &[[target[0], 232.], [target[0], 555.]])?;
        set_line(
            ctx,
            a.target_center,
            &[[target[0], target[1] - 22.1], [target[0], target[1] + 22.1]],
        )?;
        ctx.set_line(a.target_rings[0], &circle(target, 22.1))?;
        ctx.set_line(a.target_rings[1], &circle(target, 8.))?;
        let origin = screen([0.08, 0.3]);
        ctx.set_fill(
            a.source,
            &[
                page([125., 349.]),
                page([161., 349.]),
                page([174., 358.]),
                page([174., 372.]),
                page([161., 381.]),
                page([125., 381.]),
            ],
        )?;
        ctx.set_line(a.nozzle, &circle([174., 365.], 5.))?;
        arrow(
            ctx,
            a.aim,
            origin,
            [s.angle.cos() * 82., -s.angle.sin() * 82.],
        )?;
        for (id, value) in a.parameter_text.iter().zip([
            format!("v0  {:.0} km/s", s.speed / 1000.),
            format!("U  {:+.0} V", s.voltage),
            format!("B  {:+.1} mT", s.magnetic * 1000.),
            format!("q  {}e", if s.sign > 0. { "+" } else { "−" }),
        ]) {
            ctx.set_text(*id, &value)?;
        }
        for (i, t) in [
            (s.speed - 100_000.) / 200_000.,
            (s.voltage + 350.) / 700.,
            (s.magnetic + 0.008) / 0.016,
        ]
        .iter()
        .enumerate()
        {
            ctx.set_scatter(
                a.slider_knobs[i],
                &[page([120. + [0., 270., 555.][i] + t * 175., 638.])],
            )?;
        }
        self.dirty = false;
        Ok(())
    }
    fn update(&mut self, ctx: &mut FrameCtx<'_>) -> Result<(), AppError> {
        let keys = [
            ctx.mouse_down(MouseButton::Left),
            ctx.key_down(KeyCode::Space),
            ctx.key_down(KeyCode::KeyR),
            ctx.key_down(KeyCode::KeyQ),
            ctx.key_down(KeyCode::KeyB),
        ];
        let mouse = ctx.mouse_pos(Space::World).map(page);
        if keys[1] && !self.previous[1] {
            self.sim.toggle();
        }
        if keys[2] && !self.previous[2] {
            self.sim.reset();
            self.accumulator = 0.;
        }
        if keys[3] && !self.previous[3] {
            self.sim.settings.sign *= -1.;
            self.dirty = true;
        }
        if keys[4] && !self.previous[4] {
            self.sim.settings.magnetic *= -1.;
            self.dirty = true;
        }
        if keys[0] && !self.previous[0] {
            if let Some(p) = mouse {
                if p[1] < 100. && p[0] > 1090. {
                    if p[0] > 1220. {
                        self.sim.reset();
                        self.accumulator = 0.;
                    } else {
                        self.sim.toggle();
                    }
                } else if (p[1] - 638.).abs() < 18. {
                    self.drag = if (110. ..=305.).contains(&p[0]) {
                        Some(Drag::Speed)
                    } else if (380. ..=575.).contains(&p[0]) {
                        Some(Drag::Voltage)
                    } else if (665. ..=860.).contains(&p[0]) {
                        Some(Drag::Magnetic)
                    } else {
                        None
                    };
                } else if (p[0] - 1086.).abs() < 35. && (200. ..580.).contains(&p[1]) {
                    self.drag = Some(Drag::Target);
                } else if (p[0] - 168.).hypot(p[1] - 365.) < 115. {
                    self.drag = Some(Drag::Aim);
                } else if (p[0] - (100. + self.sim.settings.electric_x * 850.)).abs() < 85.
                    && (230. ..480.).contains(&p[1])
                {
                    self.drag = Some(Drag::Electric);
                } else if (p[0] - (100. + self.sim.settings.magnetic_x * 850.)).abs() < 183.
                    && (178. ..577.).contains(&p[1])
                {
                    self.drag = Some(Drag::Magnet);
                }
            }
        }
        if !keys[0] || mouse.is_none() {
            self.drag = None;
        }
        self.previous = keys;
        if let (Some(drag), Some(p)) = (self.drag, mouse) {
            let s = &mut self.sim.settings;
            match drag {
                Drag::Aim => s.angle = (-(p[1] - 365.)).atan2(p[0] - 168.).clamp(-0.35, 0.35),
                Drag::Electric => s.electric_x = ((p[0] - 100.) / 850.).clamp(0.30, 0.42),
                Drag::Magnet => {
                    s.magnetic_x = ((p[0] - 100.) / 850.).clamp(s.electric_x + 0.32, 0.86)
                }
                Drag::Target => s.target_y = ((620. - p[1]) / 850.).clamp(0.08, 0.47),
                Drag::Speed => s.speed = 100_000. + ((p[0] - 120.) / 175.).clamp(0., 1.) * 200_000.,
                Drag::Voltage => s.voltage = -350. + ((p[0] - 390.) / 175.).clamp(0., 1.) * 700.,
                Drag::Magnetic => {
                    s.magnetic = -0.008 + ((p[0] - 675.) / 175.).clamp(0., 1.) * 0.016
                }
            }
            s.magnetic_x = s.magnetic_x.max(s.electric_x + 0.32);
            self.dirty = true;
        }
        if self.dirty {
            self.sim.reset();
            self.accumulator = 0.;
            self.apparatus(ctx)?;
        }
        if self.sim.status == Status::Flying {
            self.accumulator += f64::from(ctx.dt()).min(0.05) * 1e-6;
            while self.accumulator >= DT && self.sim.status == Status::Flying {
                self.sim.step();
                self.accumulator -= DT;
            }
        }
        let particle = screen(self.sim.p);
        ctx.set_scatter(self.particle, &[page(particle)])?;
        ctx.set_scatter(self.halo, &[page(particle)])?;
        set_line(
            ctx,
            self.trail,
            &self
                .sim
                .trail
                .iter()
                .copied()
                .map(screen)
                .collect::<Vec<_>>(),
        )?;
        let vd = [
            self.sim.v[0] / 200_000. * 52.,
            -self.sim.v[1] / 200_000. * 52.,
        ];
        arrow(ctx, self.velocity, particle, vd)?;
        let f = self.sim.force_direction();
        let norm = f[0].hypot(f[1]);
        let fd = if norm > 1e-12 {
            [f[0] / norm * 40., -f[1] / norm * 40.]
        } else {
            [0.; 2]
        };
        arrow(ctx, self.force, particle, fd)?;
        ctx.set_position(
            self.vector_labels[0],
            page([particle[0] + vd[0] + 5., particle[1] + vd[1] - 5.]),
        )?;
        ctx.set_visible(self.vector_labels[1], norm > 1e-12)?;
        ctx.set_position(
            self.vector_labels[1],
            page([particle[0] + fd[0] + 5., particle[1] + fd[1] - 5.]),
        )?;
        for i in 0..2 {
            let initial = self
                .sim
                .samples
                .first()
                .map_or(1., |s| if i == 0 { s[1] / 1000. } else { s[2] });
            let mut low = initial * 0.95;
            let mut high = initial * 1.05;
            for s in &self.sim.samples {
                let value = if i == 0 { s[1] / 1000. } else { s[2] };
                low = low.min(value);
                high = high.max(value);
            }
            let margin = (high - low) * 0.1;
            low -= margin;
            high += margin;
            for j in 0..3 {
                ctx.set_text(
                    self.graph_ticks[i * 3 + j],
                    &format!("{:.0}", low + (high - low) * j as f64 / 2.),
                )?;
            }
            let pts: Vec<_> = self
                .sim
                .samples
                .iter()
                .map(|s| {
                    let value = if i == 0 { s[1] / 1000. } else { s[2] };
                    [
                        120. + i as f64 * 680. + s[0] * 1e6 / 16. * 490.,
                        811. - (value - low) / (high - low) * 90.,
                    ]
                })
                .collect();
            set_line(ctx, self.graphs[i], &pts)?;
            ctx.set_scatter(
                self.dots[i],
                &pts.last()
                    .copied()
                    .map(page)
                    .into_iter()
                    .collect::<Vec<_>>(),
            )?;
        }
        let (status, color) = match self.sim.status {
            Status::Ready => ("准备发射", GRAY),
            Status::Flying => ("飞行中", INK),
            Status::Paused => ("已暂停", GRAY),
            Status::Hit => ("命中靶心", RED),
            Status::Plate => ("撞上极板", RED),
            Status::Miss => ("未命中", GRAY),
        };
        ctx.set_text(self.status, status)?;
        ctx.set_color(self.status, color)?;
        ctx.set_text(
            self.play,
            match self.sim.status {
                Status::Flying => "暂停",
                Status::Paused => "继续",
                _ => "发射",
            },
        )?;
        ctx.set_text(
            self.readout,
            &format!(
                "t = {:.2} μs     v = {:.1} km/s     K = {:.1} eV",
                self.sim.time * 1e6,
                self.sim.speed() / 1000.,
                self.sim.energy()
            ),
        )?;
        Ok(())
    }
}

fn main() -> Result<(), AppError> {
    let path = std::path::PathBuf::from(
        std::env::var_os("WINDIR").ok_or_else(|| AppError::new("WINDIR missing"))?,
    )
    .join("Fonts/msyh.ttc");
    let bytes = std::fs::read(&path).map_err(|e| AppError::new(e.to_string()))?;
    let fonts = FontManifest::new()
        .with_face(FontFaceRecord {
            role: FontRole::Primary,
            family: "Microsoft YaHei".into(),
            path,
            sha256: format!("{:x}", Sha256::digest(bytes)),
            face_index: 0,
            weight: 400,
            license: "Local Windows font".into(),
            covers_han: true,
        })
        .map_err(|e| AppError::new(e.to_string()))?;
    App::new("PlotQ · 带电粒子实验", 1440, 900)
        .view_world([720., -450.], 900.)
        .fonts(fonts)
        .background(Color::WHITE)
        .run(Lab::setup, Lab::update)
}
