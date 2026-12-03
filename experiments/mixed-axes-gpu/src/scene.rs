//! Fixed source geometry and per-view camera metadata for the performance probe.
use matplotlib_gx_core::render::backends::scene3d::Scene3dChange;
use matplotlib_gx_core::render::primitives::stroke::projected3d::Stroke3dStyle;
use matplotlib_gx_core::render::{LineAppearance, Mesh3dVertex, Scatter3dPoint};
use matplotlib_gx_core::solve::camera3d::{Camera3dRequest, Projection3d};

pub const SIZE: u32 = 256;
pub const ACTIVE: &[u64] = &[1, 2, 3];

pub fn camera(index: usize, angle: f64) -> Camera3dRequest {
    Camera3dRequest {
        limits: [[-2.0, 2.0]; 3],
        box_aspect: [1.0; 3],
        zoom: 1.0,
        elev_deg: 90.0,
        azim_deg: -90.0 + angle,
        roll_deg: index as f64 * 5.0,
        distance: 10.0,
        projection: if index.is_multiple_of(2) {
            Projection3d::Orthographic
        } else {
            Projection3d::Perspective { focal_length: 1.0 }
        },
    }
}

pub fn color(index: usize) -> [f32; 3] {
    if index.is_multiple_of(2) {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 0.0, 1.0]
    }
}

pub fn plane(id: u64, z: f64, rgb: [f32; 3]) -> Scene3dChange {
    // A regular mesh creates enough source bytes to expose accidental rebuilds.
    let n = 32;
    let mut vertices = Vec::new();
    for y in 0..=n {
        for x in 0..=n {
            vertices.push(Mesh3dVertex {
                xyz: [
                    -1.0 + 2.0 * x as f64 / n as f64,
                    -1.0 + 2.0 * y as f64 / n as f64,
                    z,
                ],
                rgb,
            });
        }
    }
    let mut indices = Vec::new();
    for y in 0..n {
        for x in 0..n {
            let a = y * (n + 1) + x;
            indices.extend([a, a + 1, a + n + 2, a, a + n + 2, a + n + 1]);
        }
    }
    Scene3dChange::Mesh {
        id,
        vertices,
        indices,
    }
}

pub fn changes(index: usize) -> Vec<Scene3dChange> {
    vec![
        plane(
            1,
            if index.is_multiple_of(2) { 1.0 } else { -1.0 },
            color(index),
        ),
        Scene3dChange::Line {
            id: 2,
            points: Some(
                (0..1024)
                    .map(|i| {
                        [
                            -1.5 + 3.0 * i as f64 / 1023.0,
                            -1.5 + 0.05 * (i as f64 / 20.0).sin(),
                            0.0,
                        ]
                    })
                    .collect(),
            ),
            style: Stroke3dStyle {
                width_px: 2.0,
                rgb_srgb: [0.0, 0.0, 0.0],
                appearance: LineAppearance::default(),
                projected_bounds: [[-0.125, 0.125]; 2],
            },
        },
        Scene3dChange::Scatter {
            id: 3,
            points: (0..128)
                .map(|i| Scatter3dPoint {
                    xyz: [1.5, -1.5 + 3.0 * i as f64 / 127.0, 0.0],
                    rgba: [0.0, 0.0, 0.0, 0.75],
                })
                .collect(),
            diameter: 2.0,
        },
    ]
}

pub fn clip(index: usize, count: usize, overlap: bool) -> [u32; 4] {
    if overlap {
        return [0, 0, SIZE, SIZE];
    }
    let columns = (count as f64).sqrt().ceil() as u32;
    let rows = (count as u32).div_ceil(columns);
    let cell = [SIZE / columns, SIZE / rows];
    [
        (index as u32 % columns) * cell[0],
        (index as u32 / columns) * cell[1],
        cell[0],
        cell[1],
    ]
}

pub fn bounds([x, y, w, h]: [u32; 4]) -> [[f64; 2]; 2] {
    let bottom = SIZE - y - h;
    let lo = [
        -0.125 - f64::from(x) / f64::from(w) * 0.25,
        -0.125 - f64::from(bottom) / f64::from(h) * 0.25,
    ];
    [
        [lo[0], lo[0] + f64::from(SIZE) / f64::from(w) * 0.25],
        [lo[1], lo[1] + f64::from(SIZE) / f64::from(h) * 0.25],
    ]
}
