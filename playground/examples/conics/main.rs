//! Tilt a plane through a transparent double cone. One set of local (u, v)
//! coordinates drives both the 3D intersection and its 2D development.
//! Build with `python tools/build_plotq_video.py --example conics`.
use plotq::*;
use std::f64::consts::{FRAC_PI_2, TAU};
type P = [f64; 2];
type Res<T> = Result<T, AppError>;
const K: f64 = 0.76;
const H: f64 = 370.;
const U: f64 = 390.;
const V: f64 = 300.;
const X: f64 = -454.;
const SCALE: f64 = 0.92;
fn smooth(t: f64, a: f64, b: f64) -> f64 {
    let q = ((t - a) / (b - a)).clamp(0., 1.);
    q * q * q * (10. + q * (-15. + 6. * q))
}
struct Cut {
    az: f64,
    el: f64,
    angle: f64,
    d: f64,
    open: f64,
}
impl Cut {
    fn at(t: f64) -> Self {
        let p = (1. / K).atan();
        let a = smooth(t, 4., 7.);
        let b = smooth(t, 8.7, 11.7);
        let h = smooth(t, 13.8, 18.1);
        let r = smooth(t, 20.4, 24.);
        Self {
            az: 0.47
                + 0.24 * (TAU * t / 26.).sin()
                + 0.4 * smooth(t, 13.2, 17.9) * (1. - smooth(t, 20.4, 23.8)),
            el: 0.36 + 0.085 * (TAU * 2. * t / 26.).sin(),
            angle: (0.63 * a + (p - 0.63) * b + (FRAC_PI_2 - p) * h) * (1. - r),
            d: 210. + (-99. * a - 19. * b + 39. * h) * (1. - r),
            open: smooth(t, 0.35, 2.7) * (1. - smooth(t, 23.9, 25.9)),
        }
    }
    fn view(&self, [u, v]: P) -> P {
        let [x, y, z] = self.world([u, v]);
        let (s, c) = self.az.sin_cos();
        let a = [
            X + SCALE * (c * x - s * y),
            SCALE * (z * self.el.cos() + (s * x + c * y) * self.el.sin()),
        ];
        let f = self.open;
        [
            a[0] * (1. - f) + (480. + u * 1.07) * f,
            a[1] * (1. - f) + v * 1.07 * f,
        ]
    }
    // Local coordinates u,v on the moving plane. Intersect each nappe independently.
    fn branches(&self) -> [Vec<P>; 2] {
        let (s, c) = self.angle.sin_cos();
        let d = self.d;
        let vertex = d * (s - K * c) / (K * s + c);
        let second = d * (s + K * c) / (c - K * s);
        let mut hi = U;
        let mut lo = -U;
        if s > 1e-8 {
            hi = hi.min((H - d * c) / s);
            lo = lo.max((-H - d * c) / s)
        }
        if c > K * s {
            hi = hi.min(second)
        }
        let arc = |start: f64, end: f64| -> Vec<P> {
            (0..=480)
                .map(|i| {
                    let t = (i as f64 - 240.) / 240.;
                    let u = start + (end - start) * (t * TAU / 4.).sin().powi(2);
                    let v = ((K * (s * u + d * c)).powi(2) - (c * u - s * d).powi(2))
                        .max(0.)
                        .sqrt();
                    [u, t.signum() * v]
                })
                .collect()
        };
        [
            arc(vertex, hi),
            if K * s > c && second > lo + 0.01 {
                arc(second, lo)
            } else {
                vec![]
            },
        ]
    }
}
struct Sheet {
    plane: FillId,
    grid: Vec<(LineId, [P; 2])>,
    rim: LineId,
    paths: Vec<(usize, LineId)>,
    beads: Vec<(usize, ScatterId)>,
}
const CORNERS: [P; 4] = [[-U, -V], [U, -V], [U, V], [-U, V]];
impl Sheet {
    fn new(c: &mut InitCtx) -> Res<Self> {
        let plane = c.add_fill(CORNERS, FillStyle::new().color(Color([255, 192, 135, 62])))?;
        let mut grid = vec![];
        for i in -6i32..=6 {
            let p = i as f64 * 60.;
            let mut lines = vec![[[p, -V], [p, V]]];
            if i.abs() < 5 {
                lines.push([[-U, p], [U, p]])
            }
            for seg in lines {
                grid.push((
                    c.add_line(
                        seg,
                        LineStyle::new().width(1.).color(Color([
                            171,
                            110,
                            80,
                            if i == 0 { 90 } else { 40 },
                        ])),
                    )?,
                    seg,
                ))
            }
        }
        let rim = c.add_line(
            CORNERS,
            LineStyle::new()
                .width(1.45)
                .color(Color([201, 129, 84, 200])),
        )?;
        let mut paths = vec![];
        let mut beads = vec![];
        for i in 0..2 {
            for (w, col) in [(7., [255, 253, 247, 226]), (4.2, [198, 47, 99, 255])] {
                paths.push((
                    i,
                    c.add_line(
                        [[0., 0.], [1., 0.]],
                        LineStyle::new().width(w).color(Color(col)),
                    )?,
                ));
            }
            for (size, col) in [
                (20., [255, 253, 248, 255]),
                (15., [174, 34, 85, 255]),
                (7., [255, 219, 212, 255]),
            ] {
                beads.push((
                    i,
                    c.add_scatter([[0., 0.]], ScatterStyle::new().size(size).color(Color(col)))?,
                ));
            }
        }
        Ok(Self {
            plane,
            grid,
            rim,
            paths,
            beads,
        })
    }
    fn draw(&self, c: &mut FrameCtx, cut: &Cut, branches: &[Vec<P>; 2], t: f64) -> Res<()> {
        let map = |p: P| cut.view(p);
        let on = cut.open > 0.001;
        let corners = CORNERS.map(map);
        c.set_visible(self.plane, on)?;
        c.set_fill(self.plane, &corners)?;
        for (id, seg) in &self.grid {
            c.set_visible(*id, on)?;
            c.set_line(*id, &seg.map(map))?;
        }
        c.set_visible(self.rim, on)?;
        let mut border = corners.to_vec();
        border.push(corners[0]);
        c.set_line(self.rim, &border)?;
        let lines = branches
            .each_ref()
            .map(|arc| arc.iter().copied().map(map).collect::<Vec<_>>());
        for &(i, id) in &self.paths {
            let visible = on && !lines[i].is_empty();
            c.set_visible(id, visible)?;
            if visible {
                c.set_line(id, &lines[i])?;
            }
        }
        for &(i, id) in &self.beads {
            let path = &lines[i];
            let visible = on && !path.is_empty();
            c.set_visible(id, visible)?;
            if visible {
                c.set_scatter(id, &[probe(path, t)])?;
            }
        }
        Ok(())
    }
}
mod solid;
fn probe<const N: usize>(path: &[[f64; N]], t: f64) -> [f64; N] {
    let q = 240. + 224. * (t * TAU * 4. / 26.).sin();
    let j = q.floor() as usize;
    let f = q.fract();
    std::array::from_fn(|k| path[j][k] * (1. - f) + path[j + 1][k] * f)
}
fn main() -> Res<()> {
    let size = [1920, 1080];
    let (mut canvas, sheets) = App::new("Conics", size[0], size[1])
        .background(Color([255, 252, 246, 255]))
        .offscreen(|c| Ok((solid::Solid::new(c)?, Sheet::new(c)?)))?;
    let mut writer = VideoWriter::new(
        std::env::args().nth(1).unwrap_or("conics-3d.mp4".into()),
        VideoOptions {
            size,
            fps: 60,
            quantizer: 16,
            ..Default::default()
        },
    )?;
    for frame in 0..26 * 60 {
        let t = frame as f64 / 60.;
        let cut = Cut::at(t);
        let arcs = cut.branches();
        canvas.update(1. / 60., |c| {
            c.set_view([X * (1. - cut.open), 0.], 1080.)?;
            sheets.0.draw(c, &cut, &arcs, t)?;
            sheets.1.draw(c, &cut, &arcs, t)?;
            Ok(())
        })?;
        canvas.render()?;
        writer.capture(&canvas)?;
    }
    writer.finish()?;
    Ok(())
}
