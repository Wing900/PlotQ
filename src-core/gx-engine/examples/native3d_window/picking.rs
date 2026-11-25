//! Example-only preview and commit boundary. The renderer never owns the source edit.
use super::*;
use matplotlib_gx_core::solve::camera3d::{divide_clip, solve_camera3d};

type Xyz = [f64; 3];
type Pixel = [f64; 2];
const DIAMETER: f32 = 22.;

#[derive(Clone, Copy)]
struct Proposal {
    id: usize,
    base: u64,
    xyz: Xyz,
}
struct Preview {
    proposal: Proposal,
    anchor: Xyz,
    press: Pixel,
    basis: [Xyz; 2],
}
pub(super) struct Demo {
    committed: [Xyz; 2],
    revision: u64,
    preview: Option<Preview>,
    accept: bool,
    pub(super) status: &'static str,
}

fn dot(a: Xyz, b: Xyz) -> f64 {
    (0..3).map(|i| a[i] * b[i]).sum()
}
fn cross(a: Xyz, b: Xyz) -> Xyz {
    std::array::from_fn(|i| a[(i + 1) % 3] * b[(i + 2) % 3] - a[(i + 2) % 3] * b[(i + 1) % 3])
}

impl Demo {
    pub(super) fn new() -> Self {
        Self {
            committed: [[-0.65, -0.25, 0.], [0.65, 0.25, 0.]],
            revision: 0,
            preview: None,
            accept: true,
            status: "Accept mode",
        }
    }
    pub(super) fn camera() -> Camera3dRequest {
        Camera3dRequest {
            limits: [[-2., 2.]; 3],
            box_aspect: [1.; 3],
            zoom: 2.3,
            elev_deg: 26.,
            azim_deg: -65.,
            roll_deg: 0.,
            distance: 10.,
            projection: Projection3d::Orthographic,
        }
    }
    pub(super) fn active(&self) -> bool {
        self.preview.is_some()
    }
    pub(super) fn mode(&mut self, accept: bool) {
        self.accept = accept;
        self.status = if accept { "Accept mode" } else { "Reject mode" };
    }
    fn project(
        camera: &matplotlib_gx_core::solve::camera3d::Camera3d,
        size: PhysicalSize<u32>,
        xyz: Xyz,
    ) -> Option<[f64; 3]> {
        let [x, y, z] = divide_clip(camera.project_homogeneous(xyz)?, 1e-5)?;
        Some([
            (0.5 + 4. * x) * f64::from(size.width),
            (0.5 - 4. * y) * f64::from(size.height),
            z,
        ])
    }
    pub(super) fn press(
        &mut self,
        request: Camera3dRequest,
        size: PhysicalSize<u32>,
        press: Pixel,
    ) -> Option<()> {
        if size.width == 0 || size.height == 0 {
            return None;
        }
        let camera = solve_camera3d(request).ok()?;
        let (id, _) = self
            .committed
            .iter()
            .enumerate()
            .filter_map(|(id, &xyz)| {
                let [x, y, z] = Self::project(&camera, size, xyz)?;
                ((x - press[0]).hypot(y - press[1]) <= f64::from(DIAMETER) / 2. + 3.)
                    .then_some((id, z))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)))?;
        let anchor = self.committed[id];
        let m = camera.local_to_clip_matrix();
        let w = camera.project_homogeneous(anchor)?[3];
        let [x, y, z] = [0, 1, 2].map(|r| [m[r][0], m[r][1], m[r][2]]);
        let bx = cross(y, z);
        let by = cross(z, x);
        let det = dot(x, bx);
        if !det.is_finite() || det == 0. {
            return None;
        }
        let basis = [
            bx.map(|v| v / det * w / (4. * f64::from(size.width))),
            by.map(|v| -v / det * w / (4. * f64::from(size.height))),
        ];
        self.preview = Some(Preview {
            proposal: Proposal {
                id,
                base: self.revision,
                xyz: anchor,
            },
            anchor,
            press,
            basis,
        });
        self.status = "Preview";
        Some(())
    }
    pub(super) fn motion(&mut self, pixel: Pixel) {
        if let Some(p) = &mut self.preview {
            let [dx, dy] = std::array::from_fn(|i| pixel[i] - p.press[i]);
            p.proposal.xyz =
                std::array::from_fn(|i| p.anchor[i] + dx * p.basis[0][i] + dy * p.basis[1][i]);
        }
    }
    pub(super) fn cancel(&mut self) {
        self.preview = None;
        self.status = "Cancelled";
    }
    pub(super) fn release(&mut self) {
        if let Some(p) = self.preview.take() {
            let proposal = p.proposal;
            self.status = self.submit(proposal);
            println!(
                "{}: point {} @ rev {}, proposed {:?}, committed {:?}",
                self.status, proposal.id, proposal.base, proposal.xyz, self.committed[proposal.id]
            );
        }
    }
    fn submit(&mut self, p: Proposal) -> &'static str {
        if p.base != self.revision {
            return "Stale";
        }
        if !self.accept || p.xyz.iter().any(|v| !v.is_finite()) {
            return "Rejected";
        }
        if p.xyz == self.committed[p.id] {
            return "Unchanged";
        }
        self.committed[p.id] = p.xyz;
        self.revision += 1;
        "Accepted"
    }
    fn display(&self) -> [Xyz; 2] {
        let mut points = self.committed;
        if let Some(p) = &self.preview {
            points[p.proposal.id] = p.proposal.xyz;
        }
        points
    }
    pub(super) fn upload(&self, gx: &mut SurfaceRenderer<'_>) -> Result<(), RenderError> {
        let points = self.display();
        gx.set_line3d(
            &points,
            Stroke3dStyle {
                width_px: 3.,
                rgb_srgb: [0.72, 0.83, 1.],
                appearance: LineAppearance::default(),
                projected_bounds: [[-0.125, 0.125]; 2],
            },
        )?;
        gx.set_scatter3d(
            &std::array::from_fn::<_, 2, _>(|id| Scatter3dPoint {
                xyz: points[id],
                rgba: if self.preview.as_ref().is_some_and(|p| p.proposal.id == id) {
                    [1., 1., 1., 1.]
                } else if id == 0 {
                    [1., 0.62, 0.2, 1.]
                } else {
                    [0.32, 0.82, 1., 1.]
                },
            }),
            DIAMETER,
        )
    }
    pub(super) fn exercise(
        &mut self,
        request: Camera3dRequest,
        size: PhysicalSize<u32>,
        mut frame: impl FnMut(&Self),
    ) {
        let start = self.committed;
        let camera = solve_camera3d(request).unwrap();
        let [x, y, z] = Self::project(&camera, size, start[0]).unwrap();
        assert!(self.press(request, size, [0., 0.]).is_none());
        self.press(request, size, [x, y]).unwrap();
        self.motion([x + 60., y - 40.]);
        assert_eq!(self.committed, start);
        let [px, py, pz] = Self::project(&camera, size, self.display()[0]).unwrap();
        assert!(
            (px - x - 60.).abs() < 1e-8 && (py - y + 40.).abs() < 1e-8 && (pz - z).abs() < 1e-8
        );
        assert_eq!(self.display()[1], start[1]);
        frame(self);
        self.release();
        assert_eq!(self.status, "Accepted");
        assert_ne!(self.committed[0], start[0]);
        assert_eq!(self.committed[1], start[1]);
        frame(self);
        let [x, y, _] = Self::project(&camera, size, self.committed[0]).unwrap();
        self.press(request, size, [x, y]).unwrap();
        self.motion([x - 40., y + 90.]);
        self.mode(false);
        let accepted = self.committed;
        self.release();
        assert_eq!(self.status, "Rejected");
        assert_eq!(self.display(), accepted);
        frame(self);
        self.mode(true);
        self.press(request, size, [x, y]).unwrap();
        self.motion([x - 40., y + 90.]);
        self.revision += 1; // Simulate a newer owner snapshot arriving mid-drag.
        self.release();
        assert_eq!(self.status, "Stale");
        assert_eq!(self.display(), accepted);
        self.press(request, size, [x, y]).unwrap();
        self.motion([x - 40., y + 90.]);
        self.cancel();
        assert_eq!(self.display(), accepted);
        frame(self);
    }
}

#[cfg(test)]
#[test]
fn preview_accept_reject_stale_cancel() {
    Demo::new().exercise(Demo::camera(), PhysicalSize::new(960, 720), |_| {});
}

#[cfg(test)]
#[test]
fn moving_mouse_up_moves_rendered_point_up() {
    let request = Demo::camera();
    let camera = solve_camera3d(request).unwrap();
    let size = PhysicalSize::new(960, 720);
    // Match points.wgsl followed by the GPU's top-left viewport transform.
    let rendered_pixel = |xyz| {
        let [x, y, _, w] = camera.project_homogeneous(xyz).unwrap();
        [(8. * x / w + 1.) * 480., (1. - 8. * y / w) * 360.]
    };
    let mut demo = Demo::new();
    // Use a clearly off-center point so a mirrored hit test also fails.
    demo.committed[0][2] = 0.8;
    let [x, y] = rendered_pixel(demo.committed[0]);
    assert!((y - 360.).abs() > 14.);
    demo.press(request, size, [x, y]).unwrap();
    demo.motion([x, y - 50.]);
    let [px, py] = rendered_pixel(demo.display()[0]);
    assert!((px - x).abs() < 1e-8);
    assert!((py - (y - 50.)).abs() < 1e-8);
}
