//! Teaching experiment only. No physics or scene-specific API enters plotq.
use plotq::*;
use sha2::{Digest, Sha256};
use std::{collections::VecDeque, time::Instant};

const INK: Color = Color::rgba(42, 43, 44, 255);
const GRAY: Color = Color::rgba(173, 175, 175, 255);
const RED: Color = Color::rgba(161, 60, 53, 255);
const STEP: f64 = 1. / 240.;

struct Spring(usize, usize, f64, f64);
struct Physics {
    n: usize,
    rest: Vec<[f64; 2]>,
    p: Vec<[f64; 2]>,
    v: Vec<[f64; 2]>,
    force: Vec<[f64; 2]>,
    springs: Vec<Spring>,
    selected: usize,
    k: f64,
    damping: f64,
    time: f64,
    history: VecDeque<[f64; 2]>,
}
impl Physics {
    fn new(n: usize) -> Self {
        let rest: Vec<_> = (0..n * n)
            .map(|i| {
                [
                    8. * (i % n) as f64 / (n - 1) as f64,
                    6. * (i / n) as f64 / (n - 1) as f64,
                ]
            })
            .collect();
        let mut springs = Vec::new();
        for y in 0..n {
            for x in 0..n {
                let a = y * n + x;
                for (dx, dy, weight) in [(1, 0, 1.), (0, 1, 1.), (1, 1, 0.5), (-1, 1, 0.5)] {
                    let bx = x as i32 + dx;
                    if bx >= 0 && bx < n as i32 && y + dy < n {
                        let b = (y + dy) * n + bx as usize;
                        springs.push(Spring(
                            a,
                            b,
                            (rest[b][0] - rest[a][0]).hypot(rest[b][1] - rest[a][1]),
                            weight,
                        ));
                    }
                }
            }
        }
        let mut result = Self {
            n,
            p: rest.clone(),
            rest,
            v: vec![[0.; 2]; n * n],
            force: vec![[0.; 2]; n * n],
            springs,
            selected: n / 2 * n + n / 2,
            k: 120.,
            damping: 0.45,
            time: 0.,
            history: VecDeque::new(),
        };
        result.reset();
        result
    }
    fn reset(&mut self) {
        self.p.clone_from(&self.rest);
        self.v.fill([0.; 2]);
        for i in self.n..self.p.len() {
            let d = (self.rest[i][0] - 4.).powi(2) + (self.rest[i][1] - 3.).powi(2);
            self.p[i][1] += 0.65 * (-d / 1.8).exp();
        }
        self.time = 0.;
        self.history.clear();
        self.sample();
    }
    fn sample(&mut self) {
        self.history.push_back([
            self.time,
            self.p[self.selected][1] - self.rest[self.selected][1],
        ]);
        while self.history.front().is_some_and(|p| p[0] < self.time - 10.) {
            self.history.pop_front();
        }
    }
    fn step(&mut self, drag: Option<[f64; 2]>) {
        if let Some(p) = drag {
            self.p[self.selected] = p;
            self.v[self.selected] = [0.; 2];
        }
        self.force.fill([0.; 2]);
        let stiffness = self.k * ((self.n - 1) as f64 / 19.).powi(2);
        for &Spring(a, b, rest, weight) in &self.springs {
            let dx = self.p[b][0] - self.p[a][0];
            let dy = self.p[b][1] - self.p[a][1];
            let length = dx.hypot(dy).max(1e-12);
            let f = stiffness * weight * (length - rest) / length;
            self.force[a][0] += f * dx;
            self.force[a][1] += f * dy;
            self.force[b][0] -= f * dx;
            self.force[b][1] -= f * dy;
        }
        for i in self.n..self.p.len() {
            if i == self.selected && drag.is_some() {
                continue;
            }
            for axis in 0..2 {
                self.v[i][axis] += (self.force[i][axis] - self.damping * self.v[i][axis]) * STEP;
                self.p[i][axis] += self.v[i][axis] * STEP;
            }
        }
        self.time += STEP;
        if (self.time / STEP).round() as u64 % 4 == 0 {
            self.sample();
        }
    }
}

// Layout is experiment code; both versions use the same 1440 x 900 logical page.
fn screen(p: [f64; 2]) -> [f64; 2] {
    [120. + p[0] * 75., 200. + p[1] * 75.]
}
fn label(
    ctx: &mut InitCtx<'_>,
    text: &str,
    p: [f64; 2],
    size: f64,
    color: Color,
) -> Result<TextId, AppError> {
    let id = ctx.add_text(text, p, TextStyle { size, color })?;
    ctx.set_space(id, Space::Screen)?;
    ctx.set_z_index(id, 10)?;
    Ok(id)
}
fn line(
    ctx: &mut InitCtx<'_>,
    points: &[[f64; 2]],
    color: Color,
    width: f64,
) -> Result<LineId, AppError> {
    let id = ctx.add_line(points, LineStyle::new().width(width).color(color))?;
    ctx.set_space(id, Space::Screen)?;
    Ok(id)
}
struct Experiment {
    physics: Physics,
    paths: Vec<(LineId, Vec<usize>)>,
    dots: ScatterId,
    selected: ScatterId,
    trace: LineId,
    cursor: ScatterId,
    guide: LineId,
    status: TextId,
    play_label: TextId,
    parameters: TextId,
    tick_labels: [TextId; 3],
    previous: [bool; 5],
    dragging: bool,
    playing: bool,
    accumulator: f64,
    screen_points: Vec<[f64; 2]>,
    scratch: Vec<[f64; 2]>,
    curve: Vec<[f64; 2]>,
}
impl Experiment {
    fn setup(ctx: &mut InitCtx<'_>, n: usize) -> Result<Self, AppError> {
        label(ctx, "弹性网的振动", [90., 93.], 32., INK)?;
        label(ctx, "I   弹簧—质点系", [120., 155.], 18., INK)?;
        label(ctx, "II   选中质点的位移", [900., 245.], 18., INK)?;
        label(ctx, "u / m", [860., 304.], 16., INK)?;
        label(ctx, "t / s", [1305., 573.], 16., INK)?;
        label(ctx, "+1", [850., 338.], 13., GRAY)?;
        label(ctx, "0", [865., 448.], 13., GRAY)?;
        label(ctx, "−1", [850., 558.], 13., GRAY)?;
        label(ctx, "上边界固定", [360., 183.], 13., GRAY)?;
        label(ctx, "拖动任一质点，松手观察振动", [120., 741.], 16., INK)?;
        label(
            ctx,
            "空间内的运动  →  时间上的记录",
            [900., 680.],
            14.,
            GRAY,
        )?;
        label(
            ctx,
            "R 重置     空格 暂停 / 继续     ↑↓ 刚度     ←→ 阻尼",
            [120., 827.],
            14.,
            GRAY,
        )?;
        line(ctx, &[[90., 113.], [1350., 113.]], INK, 1.)?;
        line(ctx, &[[120., 200.], [720., 200.]], INK, 2.)?;
        for i in 0..31 {
            let x = 120. + i as f64 * 20.;
            line(ctx, &[[x, 200.], [x + 9., 189.]], GRAY, 0.8)?;
        }
        line(ctx, &[[900., 320.], [900., 555.], [1320., 555.]], INK, 1.)?;
        line(ctx, &[[900., 445.], [1320., 445.]], GRAY, 0.8)?;
        for x in [900., 1110., 1320.] {
            line(ctx, &[[x, 555.], [x, 561.]], INK, 1.)?;
        }
        let physics = Physics::new(n);
        let mut paths = Vec::new();
        // Continuous rows/columns reuse existing LineId; there is no batch-segment API.
        for axis in 0..2 {
            for row in 0..n {
                let ids: Vec<_> = (0..n)
                    .map(|col| {
                        if axis == 0 {
                            row * n + col
                        } else {
                            col * n + row
                        }
                    })
                    .collect();
                paths.push((line(ctx, &[], GRAY, 1.)?, ids));
            }
        }
        // Light diagonal braces are physical springs too, displayed as independent chains.
        for reverse in [false, true] {
            for start in -(n as i32 - 2)..n as i32 - 1 {
                let ids: Vec<_> = (0..n)
                    .filter_map(|y| {
                        let x = y as i32 + start;
                        (x >= 0 && x < n as i32).then(|| {
                            y * n
                                + if reverse {
                                    n - 1 - x as usize
                                } else {
                                    x as usize
                                }
                        })
                    })
                    .collect();
                paths.push((line(ctx, &[], Color::rgba(220, 221, 221, 255), 0.6)?, ids));
            }
        }
        let dots = ctx.add_scatter([], ScatterStyle::new().size(3.).color(INK))?;
        let selected = ctx.add_scatter([], ScatterStyle::new().size(9.).color(RED))?;
        let cursor = ctx.add_scatter([], ScatterStyle::new().size(5.).color(RED))?;
        for id in [dots, selected, cursor] {
            ctx.set_space(id, Space::Screen)?;
            ctx.set_z_index(id, 3)?;
        }
        let trace = line(ctx, &[], RED, 1.8)?;
        ctx.set_clip(trace, Some(ClipRect::new(900., 320., 1320., 555.)?))?;
        let guide = line(ctx, &[], RED, 1.)?;
        Ok(Self {
            physics,
            paths,
            dots,
            selected,
            cursor,
            trace,
            guide,
            status: label(ctx, "", [900., 630.], 14., INK)?,
            play_label: label(ctx, "暂停", [1140., 90.], 17., INK)?,
            parameters: label(ctx, "", [120., 785.], 16., INK)?,
            tick_labels: [
                label(ctx, "0", [900., 583.], 13., GRAY)?,
                label(ctx, "5", [1105., 583.], 13., GRAY)?,
                label(ctx, "10", [1310., 583.], 13., GRAY)?,
            ],
            previous: [false; 5],
            dragging: false,
            playing: true,
            accumulator: 0.,
            screen_points: Vec::with_capacity(n * n),
            scratch: Vec::with_capacity(n),
            curve: Vec::with_capacity(602),
        })
    }
    fn update(&mut self, ctx: &mut FrameCtx<'_>) -> Result<(), AppError> {
        let keys = [
            ctx.mouse_down(MouseButton::Left),
            ctx.key_down(KeyCode::Space),
            ctx.key_down(KeyCode::KeyR),
            ctx.key_down(KeyCode::ArrowUp),
            ctx.key_down(KeyCode::ArrowDown),
        ];
        let mouse = ctx.mouse_pos(Space::Screen);
        if keys[1] && !self.previous[1] {
            self.playing = !self.playing;
        }
        if keys[2] && !self.previous[2] {
            self.physics.reset();
            self.accumulator = 0.;
        }
        if keys[3] && !self.previous[3] {
            self.physics.k = (self.physics.k * 1.25).min(240.);
        }
        if keys[4] && !self.previous[4] {
            self.physics.k = (self.physics.k / 1.25).max(30.);
        }
        if ctx.key_down(KeyCode::ArrowRight) {
            self.physics.damping = (self.physics.damping + f64::from(ctx.dt()) * 0.3).min(2.);
        }
        if ctx.key_down(KeyCode::ArrowLeft) {
            self.physics.damping = (self.physics.damping - f64::from(ctx.dt()) * 0.3).max(0.);
        }
        if keys[0] && !self.previous[0] {
            if let Some(p) = mouse {
                if (p[1] - 85.).abs() < 25. && p[0] > 1120. {
                    if p[0] > 1260. {
                        self.physics.reset();
                        self.accumulator = 0.;
                    } else {
                        self.playing = !self.playing;
                    }
                } else {
                    let candidate = (self.physics.n..self.physics.p.len()).min_by(|&a, &b| {
                        let distance = |i| {
                            let q = screen(self.physics.p[i]);
                            (p[0] - q[0]).hypot(p[1] - q[1])
                        };
                        distance(a).total_cmp(&distance(b))
                    });
                    if let Some(i) = candidate {
                        let q = screen(self.physics.p[i]);
                        if (p[0] - q[0]).hypot(p[1] - q[1]) < 18. {
                            if i != self.physics.selected {
                                self.physics.history.clear();
                            }
                            self.physics.selected = i;
                            self.dragging = true;
                        }
                    }
                }
            }
        }
        if !keys[0] || mouse.is_none() {
            self.dragging = false;
        }
        self.previous = keys;
        let drag = mouse.filter(|_| self.dragging).map(|p| {
            [
                ((p[0] - 120.) / 75.).clamp(-0.5, 8.5),
                ((p[1] - 200.) / 75.).clamp(0.1, 6.8),
            ]
        });
        if self.playing {
            self.accumulator += f64::from(ctx.dt()).min(0.05);
            while self.accumulator >= STEP {
                self.physics.step(drag);
                self.accumulator -= STEP;
            }
        } else if let Some(p) = drag {
            let i = self.physics.selected;
            self.physics.p[i] = p;
            self.physics.v[i] = [0.; 2];
        }
        self.screen_points.clear();
        self.screen_points
            .extend(self.physics.p.iter().copied().map(screen));
        for (id, indices) in &self.paths {
            self.scratch.clear();
            self.scratch
                .extend(indices.iter().map(|&i| self.screen_points[i]));
            ctx.set_line(*id, &self.scratch)?;
        }
        ctx.set_scatter(self.dots, &self.screen_points)?;
        let selected = self.screen_points[self.physics.selected];
        ctx.set_scatter(self.selected, &[selected])?;
        let origin = screen(self.physics.rest[self.physics.selected]);
        ctx.set_line(self.guide, &[origin, selected])?;
        let start = (self.physics.time - 10.).max(0.);
        self.curve.clear();
        self.curve.extend(
            self.physics
                .history
                .iter()
                .map(|p| [900. + (p[0] - start) * 42., 445. - p[1] * 110.]),
        );
        ctx.set_line(self.trace, &self.curve)?;
        let last = self
            .curve
            .last()
            .copied()
            .filter(|p| p[1] >= 320. && p[1] <= 555.);
        ctx.set_scatter(self.cursor, &last.into_iter().collect::<Vec<_>>())?;
        for (i, id) in self.tick_labels.iter().enumerate() {
            ctx.set_text(*id, &format!("{:.0}", start + i as f64 * 5.))?;
        }
        ctx.set_text(
            self.status,
            &format!(
                "t = {:.2} s     u = {:+.3} m",
                self.physics.time,
                self.physics.p[self.physics.selected][1]
                    - self.physics.rest[self.physics.selected][1]
            ),
        )?;
        ctx.set_text(
            self.parameters,
            &format!(
                "{} × {}     m = 1     k = {:.0}     c = {:.2}",
                self.physics.n, self.physics.n, self.physics.k, self.physics.damping
            ),
        )?;
        ctx.set_text(self.play_label, if self.playing { "暂停" } else { "继续" })?;
        Ok(())
    }
}
fn main() -> Result<(), AppError> {
    let args: Vec<_> = std::env::args().collect();
    let n = args
        .windows(2)
        .find(|a| a[0] == "--n")
        .and_then(|a| a[1].parse::<usize>().ok())
        .unwrap_or(20);
    if ![20, 50, 100].contains(&n) {
        return Err(AppError::new("--n must be 20, 50 or 100"));
    }
    if args.iter().any(|a| a == "--probe") {
        let mut physics = Physics::new(n);
        let started = Instant::now();
        for _ in 0..240 {
            physics.step(None);
        }
        println!(
            "{{\"n\":{n},\"steps\":240,\"milliseconds\":{},\"selected_y\":{},\"sum_y\":{}}}",
            started.elapsed().as_secs_f64() * 1000.,
            physics.p[physics.selected][1],
            physics.p.iter().map(|p| p[1]).sum::<f64>()
        );
        return Ok(());
    }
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
    let still = args.iter().any(|a| a == "--still");
    App::new("PlotQ · 弹性网与位移曲线", 1440, 900)
        .fonts(fonts)
        .background(Color::WHITE)
        .run(
            move |ctx| {
                label(ctx, "重置", [1270., 90.], 17., INK)?;
                let mut experiment = Experiment::setup(ctx, n)?;
                if still {
                    for _ in 0..720 {
                        experiment.physics.step(None);
                    }
                    experiment.playing = false;
                }
                Ok(experiment)
            },
            Experiment::update,
        )
}
