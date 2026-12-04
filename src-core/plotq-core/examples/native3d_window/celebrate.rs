//! C09 celebration scene, rendered by PlotQ's native mesh, stroke and scatter.
use super::*;
use std::f64::consts::TAU;

pub(super) fn install(gx: &mut SurfaceRenderer<'_>) -> Result<Camera3dRequest, RenderError> {
    let (rings, sides) = (160_u32, 32_u32);
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for i in 0..rings {
        let (su, cu) = (TAU * f64::from(i) / f64::from(rings)).sin_cos();
        for j in 0..sides {
            let (sv, cv) = (TAU * f64::from(j) / f64::from(sides)).sin_cos();
            let r = 0.85 + 0.21 * cv;
            let light = (0.55 + 0.25 * sv + 0.15 * cu) as f32;
            vertices.push(Mesh3dVertex {
                xyz: [r * cu, r * su, 0.21 * sv + 0.12 * su],
                rgb: [
                    0.24 + light * 0.45,
                    0.20 + light * 0.54,
                    0.53 + light * 0.47,
                ],
            });
            let a = i * sides + j;
            let b = i * sides + (j + 1) % sides;
            let c = ((i + 1) % rings) * sides + j;
            let d = ((i + 1) % rings) * sides + (j + 1) % sides;
            indices.extend([a, b, c, b, d, c]);
        }
    }
    gx.set_mesh3d(&vertices, &indices)?;
    let orbit: Vec<_> = (0..=360)
        .map(|i| {
            let t = TAU * f64::from(i) / 360.;
            [1.35 * t.cos(), 1.28 * t.sin(), 0.40 * t.sin()]
        })
        .collect();
    gx.set_line3d(
        &orbit,
        Stroke3dStyle {
            width_px: 1.8,
            rgb_srgb: [1., 0.75, 0.29],
            appearance: LineAppearance::default(),
            projected_bounds: [[-0.125, 0.125]; 2],
        },
    )?;
    let sparkles: Vec<_> = (0..320)
        .map(|i| {
            let t = f64::from(i) * 2.399963229728653;
            let r = 1.12 + f64::from(i % 17) * 0.028;
            Scatter3dPoint {
                xyz: [r * t.cos(), r * t.sin(), 0.75 * (t * 0.173).sin()],
                rgba: if i % 5 == 0 {
                    [1., 0.77, 0.40, 0.95]
                } else {
                    [0.50, 0.86, 1., 0.55]
                },
            }
        })
        .collect();
    gx.set_scatter3d(&sparkles, 3.)?;
    Ok(Camera3dRequest {
        limits: [[-1.7, 1.7], [-1.7, 1.7], [-0.95, 0.95]],
        box_aspect: [4., 4., 2.5],
        zoom: 1.35,
        elev_deg: 31.,
        azim_deg: -56.,
        roll_deg: 0.,
        distance: 10.,
        projection: Projection3d::Perspective { focal_length: 1. },
    })
}
