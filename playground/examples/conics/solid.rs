use super::*;
type Pt = [f64; 3];
const SEG: usize = 240;
const FACE: [u32; 6] = [0, 1, 2, 0, 2, 3];
fn fill(rgba: [u8; 4]) -> FillStyle {
    FillStyle::new().color(Color(rgba))
}
fn ink(w: f64, rgba: [u8; 4]) -> LineStyle {
    LineStyle::new().width(w).color(Color(rgba))
}
fn ring(z: f64, phi: f64) -> Pt {
    [K * z.abs() * phi.cos(), K * z.abs() * phi.sin(), z]
}

impl Cut {
    pub fn camera(&self) -> Camera3dRequest {
        let (s, c) = self.az.sin_cos();
        let shift = -X * self.open / SCALE;
        let span = 1400.;
        let limits = [shift * c, -shift * s, 0.].map(|x| [x - span / 2., x + span / 2.]);
        // PlotQ normalizes the camera's box aspect and uses a vertical span of 0.25.
        let zoom = SCALE * span * 10. * 3f64.sqrt() / (1.8294640721620434 * 25. / 24. * 4320.);
        Camera3dRequest {
            limits,
            box_aspect: [1.; 3],
            zoom,
            elev_deg: self.el.to_degrees(),
            azim_deg: -90. - self.az.to_degrees(),
            roll_deg: 0.,
            distance: 10.,
            projection: Projection3d::Orthographic,
        }
    }
    pub(super) fn world(&self, [u, v]: P) -> Pt {
        let (s, c) = self.angle.sin_cos();
        [c * u - s * self.d, v, s * u + c * self.d]
    }
}
#[derive(Default)]
struct Grid {
    points: Vec<Pt>,
    indices: Vec<u32>,
}
impl Grid {
    fn quad(&mut self, p: [Pt; 4]) {
        let n = self.points.len() as u32;
        self.points.extend(p);
        self.indices.extend(FACE.map(|i| n + i));
    }
}
fn cone(c: &mut InitCtx, sign: f64) -> Res<()> {
    let (tint, wire, edge) = if sign > 0. {
        ([72, 199, 182, 90], [42, 130, 131, 87], [59, 145, 144, 255])
    } else {
        ([165, 137, 231, 98], [88, 68, 159, 74], [123, 96, 179, 255])
    };
    let at = |i: usize| TAU * i as f64 / SEG as f64;
    let z = H * sign;
    let rim: Vec<_> = (0..=SEG).map(|i| ring(z, at(i))).collect();
    let mut points = vec![[0.; 3]];
    points.extend_from_slice(&rim[..SEG]);
    let mut indices = vec![];
    let mut mesh = Grid::default();
    for i in 0..SEG {
        indices.extend([0, 1 + i as u32, 1 + ((i + 1) % SEG) as u32]);
        for j in 1..10 {
            let h = z * j as f64 / 10.;
            mesh.quad([
                ring(h - 0.65, at(i)),
                ring(h + 0.65, at(i)),
                ring(h + 0.65, at(i + 1)),
                ring(h - 0.65, at(i + 1)),
            ]);
        }
    }
    for j in 0..24 {
        let a = TAU * j as f64 / 24.;
        let off = [-0.46 * a.sin(), 0.46 * a.cos(), 0.];
        let stripe = |h: f64, b: f64| {
            let p = ring(h, a);
            std::array::from_fn(|k| p[k] + b * off[k])
        };
        mesh.quad([
            stripe(sign * 13., -1.),
            stripe(z, -1.),
            stripe(z, 1.),
            stripe(sign * 13., 1.),
        ]);
    }
    c.add_mesh3d(points, &indices, fill(tint))?;
    c.add_mesh3d(mesh.points, &mesh.indices, fill(wire))?;
    c.add_line3d(rim, ink(1.65, edge))?;
    Ok(())
}
pub struct Solid {
    face: Mesh3dId,
    grid: Mesh3dId,
    grid_uv: Vec<P>,
    indices: Vec<u32>,
    edge: Line3dId,
    silhouettes: Vec<(Line3dId, f64, f64)>,
    curves: Vec<(usize, Line3dId)>,
    beads: Vec<(usize, Scatter3dId)>,
}
impl Solid {
    pub fn new(c: &mut InitCtx) -> Res<Self> {
        let cut = Cut::at(0.);
        c.set_camera3d(cut.camera())?;
        let mut silhouettes = vec![];
        for sign in [-1., 1.] {
            cone(c, sign)?;
            for side in [-1., 1.] {
                let col = if sign > 0. {
                    [77, 154, 152, 255]
                } else {
                    [124, 106, 177, 255]
                };
                silhouettes.push((c.add_line3d([], ink(1.55, col))?, sign, side));
            }
        }
        let face = c.add_mesh3d(
            CORNERS.map(|p| cut.world(p)),
            &FACE,
            fill([255, 177, 98, 73]),
        )?;
        let mut grid_uv = vec![];
        let mut indices = vec![];
        for j in -6i32..=6 {
            for vertical in [true, false] {
                if !vertical && j.abs() >= 5 {
                    continue;
                }
                let x = j as f64 * 60.;
                let h = if vertical { V } else { U };
                let w = if j == 0 { 1. } else { 0.58 };
                let n = grid_uv.len() as u32;
                grid_uv.extend(
                    [[x - w, -h], [x + w, -h], [x + w, h], [x - w, h]]
                        .map(|[a, b]| if vertical { [a, b] } else { [b, a] }),
                );
                indices.extend(FACE.map(|i| i + n));
            }
        }
        let pts: Vec<_> = grid_uv.iter().map(|&p| cut.world(p)).collect();
        let grid = c.add_mesh3d(pts, &indices, fill([175, 100, 60, 48]))?;
        let edge = c.add_line3d([], ink(1.6, [212, 150, 106, 255]))?;
        c.add_scatter3d(
            [[0.; 3]],
            ScatterStyle::new()
                .size(7.)
                .color(Color([79, 68, 116, 255])),
        )?;
        let mut curves = vec![];
        let mut beads = vec![];
        for i in 0..2 {
            for (w, col) in [(7.3, [255, 252, 244, 255]), (4.4, [192, 39, 92, 255])] {
                curves.push((i, c.add_line3d([], ink(w, col))?));
            }
            for (w, col) in [
                (20., [255, 253, 248, 255]),
                (15., [174, 34, 85, 255]),
                (7., [255, 219, 212, 255]),
            ] {
                beads.push((
                    i,
                    c.add_scatter3d([[0.; 3]], ScatterStyle::new().size(w).color(Color(col)))?,
                ));
            }
        }
        Ok(Self {
            face,
            grid,
            grid_uv,
            indices,
            edge,
            silhouettes,
            curves,
            beads,
        })
    }
    pub fn draw(&self, c: &mut FrameCtx, cut: &Cut, branches: &[Vec<P>; 2], t: f64) -> Res<()> {
        c.set_camera3d(cut.camera())?;
        for &(line, sign, side) in &self.silhouettes {
            let a = (-sign * K * cut.el.tan()).asin();
            let angle = if side > 0. { a } else { TAU / 2. - a } - cut.az;
            c.set_line3d(line, &[[0.; 3], ring(sign * H, angle)])?;
        }
        let p = CORNERS.map(|p| cut.world(p));
        c.set_mesh3d(self.face, &p, &FACE)?;
        c.set_line3d(self.edge, &[p[0], p[1], p[2], p[3], p[0]])?;
        let pts: Vec<_> = self.grid_uv.iter().map(|&p| cut.world(p)).collect();
        c.set_mesh3d(self.grid, &pts, &self.indices)?;
        let lines = branches
            .each_ref()
            .map(|v| v.iter().map(|&p| cut.world(p)).collect::<Vec<_>>());
        for &(i, id) in &self.curves {
            c.set_line3d(id, &lines[i])?;
        }
        for &(i, id) in &self.beads {
            let path = &lines[i];
            c.set_visible(id, !path.is_empty())?;
            if !path.is_empty() {
                c.set_scatter3d(id, &[probe(path, t)])?;
            }
        }
        Ok(())
    }
}
