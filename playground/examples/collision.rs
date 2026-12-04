//! Standalone collision toy; physics, controls and trails stay outside plotq.
#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
use plotq::*;
use sha2::{Digest, Sha256};
use std::collections::VecDeque;

const INK: Color = Color::rgba(35, 39, 42, 255);
const ACCENT: Color = Color::rgba(23, 137, 133, 255);
const PALE: Color = Color::rgba(245, 247, 247, 255);
const GRAY: Color = Color::rgba(137, 145, 147, 255);
const R: f64 = 23.;
const HALF: [f64; 2] = [48., 34.];

fn rounded(x: f64, y: f64, w: f64, h: f64, r: f64) -> Vec<[f64; 2]> {
    let mut points = Vec::with_capacity(36);
    for (cx, cy, start) in [
        (x + w - r, y + r, -90.),
        (x + w - r, y + h - r, 0.),
        (x + r, y + h - r, 90.),
        (x + r, y + r, 180.),
    ] {
        for i in 0..=8 {
            let a = (start + i as f64 * 90. / 8.).to_radians();
            points.push([cx + r * a.cos(), cy + r * a.sin()]);
        }
    }
    points
}
fn fill(ctx: &mut InitCtx<'_>, color: Color, z: i32) -> Result<FillId, AppError> {
    let id = ctx.add_fill(rounded(0., 0., 2., 2., 0.5), FillStyle { color })?;
    ctx.set_space(id, Space::Screen)?;
    ctx.set_z_index(id, z)?;
    Ok(id)
}
fn line(ctx: &mut InitCtx<'_>, color: Color, width: f64, z: i32) -> Result<LineId, AppError> {
    let id = ctx.add_line(
        [[0., 0.], [1., 1.]],
        LineStyle::new().color(color).width(width),
    )?;
    ctx.set_space(id, Space::Screen)?;
    ctx.set_z_index(id, z)?;
    Ok(id)
}
fn dot(ctx: &mut InitCtx<'_>, color: Color, size: f64, z: i32) -> Result<ScatterId, AppError> {
    let id = ctx.add_scatter([[0., 0.]], ScatterStyle::new().size(size).color(color))?;
    ctx.set_space(id, Space::Screen)?;
    ctx.set_z_index(id, z)?;
    Ok(id)
}
fn label(
    ctx: &mut InitCtx<'_>,
    value: &str,
    p: [f64; 2],
    size: f64,
    color: Color,
) -> Result<TextId, AppError> {
    let id = ctx.add_text(value, p, TextStyle { size, color })?;
    ctx.set_space(id, Space::Screen)?;
    ctx.set_z_index(id, 30)?;
    Ok(id)
}
#[derive(Clone, Copy)]
enum Drag {
    Paddle([f64; 2]),
    Ball([f64; 2]),
    Elastic,
}
struct Toy {
    size: [f64; 2],
    paddle: [f64; 2],
    ball: [f64; 2],
    velocity: [f64; 2],
    playing: bool,
    held: bool,
    keys: [bool; 2],
    drag: Option<Drag>,
    elastic: f64,
    history: VecDeque<[f64; 2]>,
    flash: f64,
    contact: [f64; 2],
    field: FillId,
    edge: LineId,
    paddle_body: FillId,
    paddle_shadow: FillId,
    grips: [LineId; 3],
    ball_body: ScatterId,
    ball_shadow: ScatterId,
    shine: ScatterId,
    trails: [LineId; 3],
    ripple: LineId,
    buttons: [FillId; 2],
    button_text: [TextId; 2],
    elastic_label: TextId,
    elastic_track: LineId,
    elastic_dot: ScatterId,
    hint: TextId,
}
impl Toy {
    fn setup(ctx: &mut InitCtx<'_>) -> Result<Self, AppError> {
        label(ctx, "碰撞", [48., 64.], 28., INK)?;
        label(ctx, "拖动滑块 · 撞击小球", [49., 91.], 13., GRAY)?;
        Ok(Self {
            size: [0.; 2],
            paddle: [0.; 2],
            ball: [0.; 2],
            velocity: [0.; 2],
            playing: false,
            held: false,
            keys: [false; 2],
            drag: None,
            elastic: 0.9,
            history: VecDeque::with_capacity(500),
            flash: 1.,
            contact: [0.; 2],
            field: fill(ctx, PALE, -20)?,
            edge: line(ctx, Color::rgba(224, 229, 229, 255), 1., -19)?,
            paddle_body: fill(ctx, INK, 10)?,
            paddle_shadow: fill(ctx, Color::rgba(0, 0, 0, 15), 5)?,
            grips: [
                line(ctx, Color::rgba(112, 119, 121, 255), 2., 11)?,
                line(ctx, Color::rgba(112, 119, 121, 255), 2., 11)?,
                line(ctx, Color::rgba(112, 119, 121, 255), 2., 11)?,
            ],
            ball_body: dot(ctx, ACCENT, 2. * R, 10)?,
            ball_shadow: dot(ctx, Color::rgba(0, 0, 0, 18), 2. * R + 3., 5)?,
            shine: dot(ctx, Color::rgba(255, 255, 255, 110), 9., 11)?,
            trails: [
                line(ctx, Color::rgba(23, 137, 133, 28), 1.5, 0)?,
                line(ctx, Color::rgba(23, 137, 133, 60), 2., 1)?,
                line(ctx, Color::rgba(23, 137, 133, 115), 2.5, 2)?,
            ],
            ripple: line(ctx, ACCENT, 1.5, 15)?,
            buttons: [fill(ctx, INK, 20)?, fill(ctx, PALE, 20)?],
            button_text: [
                label(ctx, "播放", [0., 0.], 14., Color::WHITE)?,
                label(ctx, "重置", [0., 0.], 14., INK)?,
            ],
            elastic_label: label(ctx, "弹性", [0., 0.], 12., GRAY)?,
            elastic_track: line(ctx, Color::rgba(210, 218, 218, 255), 2.5, 20)?,
            elastic_dot: dot(ctx, INK, 11., 21)?,
            hint: label(ctx, "暂停时可拖动小球布置起点", [0., 0.], 12., GRAY)?,
        })
    }
    fn reset(&mut self) {
        self.paddle = [self.size[0] * 0.25, self.size[1] * 0.53];
        self.ball = [self.size[0] * 0.62, self.size[1] * 0.48];
        self.velocity = [0.; 2];
        self.history.clear();
        self.history.push_back(self.ball);
        self.flash = 1.;
        self.playing = false;
        self.drag = None;
    }
    fn bounds(&self) -> [f64; 4] {
        [49., 126., self.size[0] - 49., self.size[1] - 88.]
    }
    fn collide(&mut self, paddle_v: [f64; 2]) {
        let nearest = [
            self.ball[0].clamp(self.paddle[0] - HALF[0], self.paddle[0] + HALF[0]),
            self.ball[1].clamp(self.paddle[1] - HALF[1], self.paddle[1] + HALF[1]),
        ];
        let d = [self.ball[0] - nearest[0], self.ball[1] - nearest[1]];
        let length = d[0].hypot(d[1]);
        if length >= R {
            return;
        }
        let (normal, penetration) = if length > 1e-8 {
            ([d[0] / length, d[1] / length], R - length)
        } else {
            let delta = [self.ball[0] - self.paddle[0], self.ball[1] - self.paddle[1]];
            let gap = [HALF[0] - delta[0].abs(), HALF[1] - delta[1].abs()];
            if gap[0] < gap[1] {
                ([if delta[0] >= 0. { 1. } else { -1. }, 0.], R + gap[0])
            } else {
                ([0., if delta[1] >= 0. { 1. } else { -1. }], R + gap[1])
            }
        };
        for axis in 0..2 {
            self.ball[axis] += normal[axis] * (penetration + 0.01);
        }
        let relative = (self.velocity[0] - paddle_v[0]) * normal[0]
            + (self.velocity[1] - paddle_v[1]) * normal[1];
        if relative < 0. {
            for axis in 0..2 {
                self.velocity[axis] -= (1. + self.elastic) * relative * normal[axis];
            }
            if relative < -35. {
                self.flash = 0.;
                self.contact = nearest;
            }
        }
    }
    fn update(&mut self, ctx: &mut FrameCtx<'_>) -> Result<(), AppError> {
        let [w, h] = ctx.viewport_size();
        // Keep a valid field even when minimized or resized below the intended layout.
        let previous_size = self.size;
        self.size = [w.max(600.), h.max(420.)];
        if previous_size != self.size {
            self.reset();
        }
        let bounds = self.bounds();
        let down = ctx.mouse_down(MouseButton::Left);
        let mouse = ctx.mouse_pos(Space::Screen);
        let pressed = down && !self.held;
        let keys = [ctx.key_down(KeyCode::Space), ctx.key_down(KeyCode::KeyR)];
        if keys[0] && !self.keys[0] {
            self.playing = !self.playing;
        }
        if keys[1] && !self.keys[1] {
            self.reset();
        }
        self.keys = keys;
        if pressed {
            if let Some(p) = mouse {
                if p[1] >= 38. && p[1] <= 80. {
                    if p[0] >= w - 232. && p[0] <= w - 142. {
                        self.playing = !self.playing;
                    }
                    if p[0] >= w - 130. && p[0] <= w - 40. {
                        self.reset();
                    }
                } else if (p[1] - (h - 38.)).abs() < 16. && p[0] >= w - 210. && p[0] <= w - 60. {
                    self.drag = Some(Drag::Elastic);
                } else if (p[0] - self.paddle[0]).abs() < HALF[0] + 5.
                    && (p[1] - self.paddle[1]).abs() < HALF[1] + 5.
                {
                    self.drag = Some(Drag::Paddle([self.paddle[0] - p[0], self.paddle[1] - p[1]]));
                } else if !self.playing && (p[0] - self.ball[0]).hypot(p[1] - self.ball[1]) < R + 5.
                {
                    self.drag = Some(Drag::Ball([self.ball[0] - p[0], self.ball[1] - p[1]]));
                }
            }
        }
        if !down {
            self.drag = None;
        }
        self.held = down;
        let dt = f64::from(ctx.dt()).clamp(0.0001, 0.05);
        let mut target = self.paddle;
        if let (Some(drag), Some(p)) = (self.drag, mouse) {
            match drag {
                Drag::Elastic => {
                    self.elastic = (0.5 + (p[0] - (w - 210.)) / 150. * 0.5).clamp(0.5, 1.)
                }
                Drag::Paddle(offset) => target = [p[0] + offset[0], p[1] + offset[1]],
                Drag::Ball(offset) => {
                    self.ball = [
                        (p[0] + offset[0]).clamp(bounds[0] + R, bounds[2] - R),
                        (p[1] + offset[1]).clamp(bounds[1] + R, bounds[3] - R),
                    ];
                    self.velocity = [0.; 2];
                    self.history.clear();
                    self.history.push_back(self.ball);
                }
            }
        }
        for axis in 0..2 {
            target[axis] = target[axis].clamp(
                bounds[axis] + HALF[axis] + 1.,
                bounds[axis + 2] - HALF[axis] - 1.,
            );
        }
        if self.playing {
            let movement = [target[0] - self.paddle[0], target[1] - self.paddle[1]];
            let factor = (1300. * dt / movement[0].hypot(movement[1]).max(1e-8)).min(1.);
            let pv = [movement[0] * factor / dt, movement[1] * factor / dt];
            let steps = (dt / 0.002).ceil() as usize;
            let step = dt / steps as f64;
            for _ in 0..steps {
                for axis in 0..2 {
                    self.paddle[axis] += pv[axis] * step;
                    self.ball[axis] += self.velocity[axis] * step;
                }
                self.collide(pv);
                for axis in 0..2 {
                    let lo = bounds[axis] + R;
                    let hi = bounds[axis + 2] - R;
                    if self.ball[axis] < lo {
                        self.ball[axis] = lo;
                        self.velocity[axis] = self.velocity[axis].abs() * self.elastic;
                    }
                    if self.ball[axis] > hi {
                        self.ball[axis] = hi;
                        self.velocity[axis] = -self.velocity[axis].abs() * self.elastic;
                    }
                    self.velocity[axis] *= (-0.22 * step).exp();
                }
                let speed = self.velocity[0].hypot(self.velocity[1]);
                if speed > 2000. {
                    for v in &mut self.velocity {
                        *v *= 2000. / speed;
                    }
                }
                if speed < 1. {
                    self.velocity = [0.; 2];
                }
                let last = self.history.back().copied().unwrap_or(self.ball);
                if (self.ball[0] - last[0]).hypot(self.ball[1] - last[1]) >= 2.5 {
                    self.history.push_back(self.ball);
                    if self.history.len() > 500 {
                        self.history.pop_front();
                    }
                }
            }
            self.flash = (self.flash + dt / 0.4).min(1.);
        } else {
            self.paddle = target;
        }
        // All decoration is made from retained lines, fills, text and scatter.
        let ring = rounded(
            bounds[0],
            bounds[1],
            bounds[2] - bounds[0],
            bounds[3] - bounds[1],
            18.,
        );
        ctx.set_fill(self.field, &ring)?;
        let mut edge = ring;
        edge.push(edge[0]);
        ctx.set_line(self.edge, &edge)?;
        for (i, id) in self.buttons.iter().enumerate() {
            ctx.set_fill(
                *id,
                &rounded(w - 232. + i as f64 * 102., 38., 90., 42., 10.),
            )?;
            ctx.set_position(self.button_text[i], [w - 201. + i as f64 * 102., 64.])?;
        }
        ctx.set_text(
            self.button_text[0],
            if self.playing { "暂停" } else { "播放" },
        )?;
        ctx.set_color(self.buttons[0], if self.playing { ACCENT } else { INK })?;
        ctx.set_position(self.hint, [49., h - 33.])?;
        ctx.set_position(self.elastic_label, [w - 252., h - 33.])?;
        ctx.set_line(
            self.elastic_track,
            &[[w - 210., h - 38.], [w - 60., h - 38.]],
        )?;
        ctx.set_scatter(
            self.elastic_dot,
            &[[w - 210. + (self.elastic - 0.5) / 0.5 * 150., h - 38.]],
        )?;
        ctx.set_fill(
            self.paddle_shadow,
            &rounded(
                self.paddle[0] - HALF[0],
                self.paddle[1] - HALF[1] + 6.,
                96.,
                68.,
                12.,
            ),
        )?;
        ctx.set_fill(
            self.paddle_body,
            &rounded(
                self.paddle[0] - HALF[0],
                self.paddle[1] - HALF[1],
                96.,
                68.,
                12.,
            ),
        )?;
        for (i, id) in self.grips.iter().enumerate() {
            let x = self.paddle[0] + (i as f64 - 1.) * 8.;
            ctx.set_line(*id, &[[x, self.paddle[1] - 10.], [x, self.paddle[1] + 10.]])?;
        }
        ctx.set_scatter(self.ball_shadow, &[[self.ball[0], self.ball[1] + 5.]])?;
        ctx.set_scatter(self.ball_body, &[self.ball])?;
        ctx.set_scatter(self.shine, &[[self.ball[0] - 7., self.ball[1] - 8.]])?;
        let history = self.history.iter().copied().collect::<Vec<_>>();
        for i in 0..3 {
            let start = history.len() * i / 3;
            let end = (history.len() * (i + 1) / 3 + 1).min(history.len());
            ctx.set_line(self.trails[i], &history[start..end])?;
        }
        ctx.set_visible(self.ripple, self.flash < 1.)?;
        if self.flash < 1. {
            let radius = 7. + self.flash * 38.;
            let circle = (0..=48)
                .map(|i| {
                    let a = i as f64 * std::f64::consts::TAU / 48.;
                    [
                        self.contact[0] + radius * a.cos(),
                        self.contact[1] + radius * a.sin(),
                    ]
                })
                .collect::<Vec<_>>();
            ctx.set_line(self.ripple, &circle)?;
            ctx.set_color(
                self.ripple,
                Color::rgba(23, 137, 133, ((1. - self.flash) * 160.) as u8),
            )?;
        }
        Ok(())
    }
}
fn fonts() -> Result<FontManifest, AppError> {
    let path = std::path::PathBuf::from(
        std::env::var_os("WINDIR")
            .ok_or_else(|| AppError::new("Windows font directory missing"))?,
    )
    .join("Fonts/msyh.ttc");
    let bytes = std::fs::read(&path).map_err(|e| AppError::new(e.to_string()))?;
    FontManifest::new()
        .with_face(FontFaceRecord {
            role: FontRole::Primary,
            family: "Microsoft YaHei".into(),
            path,
            sha256: format!("{:x}", Sha256::digest(bytes)),
            face_index: 0,
            weight: 400,
            license: "Local Windows system font".into(),
            covers_han: true,
        })
        .map_err(|e| AppError::new(e.to_string()))
}
fn main() -> Result<(), AppError> {
    App::new("PlotQ · 碰撞", 1200, 800)
        .fonts(fonts()?)
        .background(Color::WHITE)
        .run(Toy::setup, Toy::update)
}
