//! Native projectile lab: retained primitives, analytic motion, screen-space controls.
#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
use plotq::*;
use sha2::{Digest, Sha256};

const INK: Color = Color::rgba(30, 34, 38, 255);
const MUTED: Color = Color::rgba(110, 117, 122, 255);
const LIGHT: Color = Color::rgba(236, 239, 239, 255);
const PANEL: Color = Color::rgba(248, 249, 249, 255);
const ACCENT: Color = Color::rgba(23, 131, 126, 255);
const G: f64 = 9.8;

#[derive(Clone, Copy)]
struct Launch {
    speed: f64,
    angle: f64,
    height: f64,
}
impl Default for Launch {
    fn default() -> Self {
        Self {
            speed: 20.,
            angle: 45.,
            height: 0.,
        }
    }
}
impl Launch {
    fn velocity(self) -> [f64; 2] {
        let a = self.angle.to_radians();
        [self.speed * a.cos(), self.speed * a.sin()]
    }
    fn duration(self) -> f64 {
        let vy = self.velocity()[1];
        (vy + (vy * vy + 2. * G * self.height).sqrt()) / G
    }
    fn point(self, t: f64) -> [f64; 2] {
        let [vx, vy] = self.velocity();
        [vx * t, (self.height + vy * t - 0.5 * G * t * t).max(0.)]
    }
    fn peak(self) -> f64 {
        self.height + self.velocity()[1].powi(2) / (2. * G)
    }
    fn range(self) -> f64 {
        self.velocity()[0] * self.duration()
    }
    fn values(self) -> [f64; 3] {
        [self.speed, self.angle, self.height]
    }
    fn change(&mut self, index: usize, fraction: f64) {
        let (low, high) = [(5., 40.), (10., 80.), (0., 20.)][index];
        let value = ((low + fraction.clamp(0., 1.) * (high - low)) * 10.).round() / 10.;
        match index {
            0 => self.speed = value,
            1 => self.angle = value,
            _ => self.height = value,
        }
    }
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> [[f64; 2]; 4] {
    [[x, y], [x + w, y], [x + w, y + h], [x, y + h]]
}
fn text(
    ctx: &mut InitCtx<'_>,
    value: &str,
    p: [f64; 2],
    size: f64,
    color: Color,
) -> Result<TextId, AppError> {
    let id = ctx.add_text(value, p, TextStyle { size, color })?;
    ctx.set_space(id, Space::Screen)?;
    ctx.set_z_index(id, 20)?;
    Ok(id)
}
fn line(ctx: &mut InitCtx<'_>, style: LineStyle, z: i32) -> Result<LineId, AppError> {
    let id = ctx.add_line([[0., 0.], [1., 1.]], style)?;
    ctx.set_space(id, Space::Screen)?;
    ctx.set_z_index(id, z)?;
    Ok(id)
}
fn fill(ctx: &mut InitCtx<'_>, color: Color, z: i32) -> Result<FillId, AppError> {
    let id = ctx.add_fill(rect(0., 0., 1., 1.), FillStyle { color })?;
    ctx.set_space(id, Space::Screen)?;
    ctx.set_z_index(id, z)?;
    Ok(id)
}

struct Slider {
    label: TextId,
    track: LineId,
    active: LineId,
    knob: ScatterId,
}
struct Lab {
    launch: Launch,
    time: f64,
    playing: bool,
    held: bool,
    keys: [bool; 2],
    dragging: Option<usize>,
    size: [f64; 2],
    refresh: bool,
    panels: [FillId; 2],
    buttons: [FillId; 2],
    button_text: [TextId; 2],
    sliders: Vec<Slider>,
    grids: Vec<LineId>,
    ticks: Vec<TextId>,
    axes: LineId,
    preview: LineId,
    trail: LineId,
    velocity: LineId,
    ball: ScatterId,
    position: TextId,
    result: [TextId; 3],
    status: TextId,
    footer: [TextId; 2],
    readout_time: f64,
}
impl Lab {
    fn setup(ctx: &mut InitCtx<'_>) -> Result<Self, AppError> {
        text(ctx, "力学实验 / 01", [32., 38.], 13., MUTED)?;
        text(ctx, "斜抛运动", [32., 83.], 30., INK)?;
        text(ctx, "设置初始条件，观察轨迹与落点", [32., 114.], 14., MUTED)?;
        let panels = [fill(ctx, PANEL, -10)?, fill(ctx, PANEL, -10)?];
        text(ctx, "初始条件", [52., 181.], 17., INK)?;
        let mut sliders = Vec::new();
        for _ in 0..3 {
            let knob = ctx.add_scatter([[0., 0.]], ScatterStyle::new().size(14.).color(ACCENT))?;
            ctx.set_space(knob, Space::Screen)?;
            ctx.set_z_index(knob, 12)?;
            sliders.push(Slider {
                label: text(ctx, "", [0., 0.], 15., INK)?,
                track: line(
                    ctx,
                    LineStyle::new()
                        .width(3.)
                        .color(Color::rgba(210, 216, 216, 255)),
                    10,
                )?,
                active: line(ctx, LineStyle::new().width(3.).color(ACCENT), 11)?,
                knob,
            });
        }
        let buttons = [fill(ctx, INK, 10)?, fill(ctx, LIGHT, 10)?];
        let button_text = [
            text(ctx, "播放", [91., 510.], 16., Color::WHITE)?,
            text(ctx, "重置", [217., 510.], 16., INK)?,
        ];
        text(ctx, "物理题模型", [52., 579.], 16., INK)?;
        text(ctx, "小球以设定速度和角度抛出。", [52., 612.], 13., MUTED)?;
        text(ctx, "求落地时间、射程与最高点。", [52., 638.], 13., MUTED)?;
        text(ctx, "忽略空气阻力，g = 9.8 m/s²", [52., 676.], 12., MUTED)?;
        text(ctx, "修改参数会暂停并回到起点", [52., 702.], 12., MUTED)?;
        text(ctx, "x = v₀ cosθ · t", [376., 190.], 18., MUTED)?;
        text(ctx, "y = h₀ + v₀ sinθ · t − ½gt²", [376., 224.], 18., MUTED)?;
        text(
            ctx,
            "虚线：预计轨迹     实线：已走轨迹     箭头：速度方向",
            [376., 265.],
            13.,
            MUTED,
        )?;
        let mut grids = Vec::new();
        let mut ticks = Vec::new();
        for _ in 0..10 {
            grids.push(line(ctx, LineStyle::new().color(LIGHT).width(1.), -5)?);
            ticks.push(text(ctx, "", [0., 0.], 11., MUTED)?);
        }
        let ball = ctx.add_scatter([[0., 0.]], ScatterStyle::new().size(16.).color(ACCENT))?;
        ctx.set_space(ball, Space::Screen)?;
        ctx.set_z_index(ball, 8)?;
        Ok(Self {
            launch: Launch::default(),
            time: 0.,
            playing: false,
            held: false,
            keys: [false; 2],
            dragging: None,
            size: [0.; 2],
            refresh: true,
            panels,
            buttons,
            button_text,
            sliders,
            grids,
            ticks,
            axes: line(ctx, LineStyle::new().color(INK).width(1.3), 0)?,
            preview: line(
                ctx,
                LineStyle::new()
                    .color(Color::rgba(180, 188, 188, 255))
                    .width(1.2)
                    .dashed(&[5., 5.])?,
                1,
            )?,
            trail: line(ctx, LineStyle::new().color(ACCENT).width(2.4), 3)?,
            velocity: line(ctx, LineStyle::new().color(INK).width(1.2), 5)?,
            ball,
            position: text(ctx, "", [0., 0.], 12., INK)?,
            result: [
                text(ctx, "", [0., 0.], 16., INK)?,
                text(ctx, "", [0., 0.], 16., INK)?,
                text(ctx, "", [0., 0.], 16., INK)?,
            ],
            status: text(ctx, "", [376., 88.], 15., ACCENT)?,
            footer: [
                text(ctx, "", [0., 0.], 13., INK)?,
                text(
                    ctx,
                    "空格：播放 / 暂停    R：重置    拖动左侧滑条调整参数",
                    [0., 0.],
                    12.,
                    MUTED,
                )?,
            ],
            readout_time: -1.,
        })
    }
    fn reset(&mut self) {
        self.time = 0.;
        self.playing = false;
        self.refresh = true;
    }
    fn toggle(&mut self) {
        if self.time >= self.launch.duration() {
            self.time = 0.;
        }
        self.playing = !self.playing;
        self.refresh = true;
    }
    fn update(&mut self, ctx: &mut FrameCtx<'_>) -> Result<(), AppError> {
        let size = ctx.viewport_size();
        let resized = self.size != size;
        let mut layout_dirty = resized;
        self.size = size;
        let mouse = ctx.mouse_pos(Space::Screen);
        let down = ctx.mouse_down(MouseButton::Left);
        let pressed = down && !self.held;
        let keys = [ctx.key_down(KeyCode::Space), ctx.key_down(KeyCode::KeyR)];
        if keys[0] && !self.keys[0] {
            self.toggle();
        }
        if keys[1] && !self.keys[1] {
            self.reset();
        }
        self.keys = keys;
        if pressed {
            if let Some([x, y]) = mouse {
                if (480. ..526.).contains(&y) {
                    if (52. ..162.).contains(&x) {
                        self.toggle();
                    }
                    if (178. ..288.).contains(&x) {
                        self.reset();
                    }
                }
                for i in 0..3 {
                    if (42. ..298.).contains(&x) && (y - (248. + i as f64 * 78.)).abs() < 18. {
                        self.dragging = Some(i);
                    }
                }
            }
        }
        if !down {
            self.dragging = None;
        }
        if let (Some(i), Some([x, _])) = (self.dragging, mouse) {
            let previous = self.launch.values();
            self.launch.change(i, (x - 52.) / 236.);
            if self.launch.values() != previous {
                layout_dirty = true;
                self.reset();
            }
        }
        self.held = down;
        if self.playing {
            self.time = (self.time + f64::from(ctx.dt()).min(0.1)).min(self.launch.duration());
            if self.time >= self.launch.duration() {
                self.playing = false;
            }
            self.refresh = true;
        }
        if resized {
            self.refresh = true;
        }
        if !self.refresh {
            return Ok(());
        }
        self.refresh = false;
        let [width, height] = size;
        let chart_right = (width - 48.).max(530.);
        let ground = (height - 150.).max(410.);
        let left = 395.;
        let available_height = (ground - 158.).max(140.);
        let xmax = (self.launch.range() * 1.15).max(20.);
        let ymax = (self.launch.peak() * 1.3).max(12.);
        let scale = ((chart_right - left) / xmax).min(available_height / ymax);
        let project = |p: [f64; 2]| [left + p[0] * scale, ground - p[1] * scale];
        if resized {
            ctx.set_fill(self.panels[0], &rect(32., 145., 276., 582.))?;
            ctx.set_fill(
                self.panels[1],
                &rect(352., ground + 52., (width - 384.).max(180.), 65.),
            )?;
            ctx.set_fill(self.buttons[0], &rect(52., 480., 110., 46.))?;
            ctx.set_fill(self.buttons[1], &rect(178., 480., 110., 46.))?;
            ctx.set_position(self.footer[0], [376., ground + 79.])?;
            ctx.set_position(self.footer[1], [376., ground + 103.])?;
        }
        if layout_dirty {
            let names = ["初速度", "发射角度", "初始高度"];
            let units = ["m/s", "°", "m"];
            for (i, slider) in self.sliders.iter().enumerate() {
                let y = 248. + i as f64 * 78.;
                let (low, high) = [(5., 40.), (10., 80.), (0., 20.)][i];
                let value = self.launch.values()[i];
                let end = 52. + (value - low) / (high - low) * 236.;
                ctx.set_text(
                    slider.label,
                    &format!("{}   {:.1} {}", names[i], value, units[i]),
                )?;
                ctx.set_position(slider.label, [52., y - 24.])?;
                ctx.set_line(slider.track, &[[52., y], [288., y]])?;
                ctx.set_line(slider.active, &[[52., y], [end, y]])?;
                ctx.set_scatter(slider.knob, &[[end, y]])?;
            }
            for i in 0..5 {
                let x = xmax * i as f64 / 4.;
                let y = ymax * i as f64 / 4.;
                ctx.set_line(self.grids[i], &[project([x, 0.]), project([x, ymax])])?;
                ctx.set_line(self.grids[i + 5], &[project([0., y]), project([xmax, y])])?;
                ctx.set_text(self.ticks[i], &format!("{x:.0}"))?;
                ctx.set_position(self.ticks[i], [project([x, 0.])[0] - 5., ground + 22.])?;
                ctx.set_text(self.ticks[i + 5], &format!("{y:.0}"))?;
                ctx.set_position(self.ticks[i + 5], [left - 31., project([0., y])[1] + 4.])?;
            }
            ctx.set_line(
                self.axes,
                &[project([0., ymax]), project([0., 0.]), project([xmax, 0.])],
            )?;
        }
        let trajectory = |end: f64| {
            (0..=160)
                .map(|i| project(self.launch.point(end * i as f64 / 160.)))
                .collect::<Vec<_>>()
        };
        if layout_dirty {
            ctx.set_line(self.preview, &trajectory(self.launch.duration()))?;
        }
        ctx.set_line(self.trail, &trajectory(self.time))?;
        let p = self.launch.point(self.time);
        let screen = project(p);
        ctx.set_scatter(self.ball, &[screen])?;
        let [vx, vy0] = self.launch.velocity();
        let vy = vy0 - G * self.time;
        let norm = vx.hypot(vy).max(1e-6);
        let tip = [screen[0] + 38. * vx / norm, screen[1] - 38. * vy / norm];
        ctx.set_line(
            self.velocity,
            &[
                screen,
                tip,
                [
                    tip[0] - 7. * vx / norm - 4. * vy / norm,
                    tip[1] + 7. * vy / norm - 4. * vx / norm,
                ],
                tip,
                [
                    tip[0] - 7. * vx / norm + 4. * vy / norm,
                    tip[1] + 7. * vy / norm + 4. * vx / norm,
                ],
            ],
        )?;
        ctx.set_visible(self.velocity, self.time < self.launch.duration())?;
        let status = if self.playing {
            "运动中"
        } else if self.time >= self.launch.duration() {
            "已落地 · 再次播放可重来"
        } else if self.time > 0. {
            "已暂停"
        } else {
            "准备就绪"
        };
        ctx.set_text(self.status, status)?;
        ctx.set_text(
            self.button_text[0],
            if self.playing { "暂停" } else { "播放" },
        )?;
        ctx.set_color(self.buttons[0], if self.playing { ACCENT } else { INK })?;
        if (self.time - self.readout_time).abs() > 0.05 || !self.playing || resized {
            ctx.set_text(
                self.footer[0],
                &format!(
                    "t = {:.2} s     x = {:.2} m     y = {:.2} m     速度 = {:.2} m/s",
                    self.time,
                    p[0],
                    p[1],
                    vx.hypot(vy)
                ),
            )?;
            self.readout_time = self.time;
        }
        if layout_dirty {
            ctx.set_text(self.position, "x / m    ·    y / m")?;
            ctx.set_position(self.position, [chart_right - 115., ground + 42.])?;
            for (i, content) in [
                format!("落地时间  {:.2} s", self.launch.duration()),
                format!("水平射程  {:.2} m", self.launch.range()),
                format!("最高点  {:.2} m", self.launch.peak()),
            ]
            .iter()
            .enumerate()
            {
                ctx.set_text(self.result[i], content)?;
                ctx.set_position(
                    self.result[i],
                    [376. + i as f64 * ((width - 420.) / 3.).max(120.), 124.],
                )?;
            }
        }
        Ok(())
    }
}

fn chinese_fonts() -> Result<FontManifest, AppError> {
    let path = std::path::PathBuf::from(
        std::env::var_os("WINDIR").ok_or_else(|| AppError::new("需要 Windows 字体目录"))?,
    )
    .join("Fonts/msyh.ttc");
    let bytes =
        std::fs::read(&path).map_err(|e| AppError::new(format!("无法读取微软雅黑：{e}")))?;
    FontManifest::new()
        .with_face(FontFaceRecord {
            role: FontRole::Primary,
            family: "Microsoft YaHei".into(),
            path,
            sha256: format!("{:x}", Sha256::digest(&bytes)),
            face_index: 0,
            weight: 400,
            license: "Microsoft Windows system font; loaded from local installation".into(),
            covers_han: true,
        })
        .map_err(|e| AppError::new(e.to_string()))
}

fn main() -> Result<(), AppError> {
    App::new("PlotQ 斜抛运动实验", 1280, 820)
        .fonts(chinese_fonts()?)
        .background(Color::WHITE)
        .run(Lab::setup, Lab::update)
}
