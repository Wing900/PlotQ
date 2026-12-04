//! Resident fixed-corner native 3D axes and projected label anchors.
use crate::{
    render::{
        OffscreenRenderer, RenderError,
        primitives::stroke::{
            LineAppearance,
            projected3d::{ProjectedStroke3d, Stroke3dStyle},
        },
        projection3d::ResidentSegments,
    },
    solve::camera3d::{Camera3dRequest, divide_clip, solve_camera3d},
};

pub(super) struct ResidentAxes {
    pub(super) stroke: (ResidentSegments, ProjectedStroke3d),
    anchors: [(char, [f64; 3]); 3],
}

/// Axis title anchor in physical framebuffer pixels, origin at top left.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Axis3dLabel {
    /// Axis name (`X`, `Y` or `Z`).
    pub axis: char,
    /// Pixel position suitable for a text overlay.
    pub pixel: [f32; 2],
}

impl OffscreenRenderer {
    /// Install a fixed-corner axis triad with equally spaced ticks.
    /// Limits may be reversed. Reinstall when axis limits change, not on orbit.
    /// Invalid input leaves the previous axes installed.
    pub fn set_axes3d(
        &mut self,
        limits: [[f64; 2]; 3],
        intervals: u32,
        rgb: [f32; 3],
    ) -> Result<(), RenderError> {
        let (points, anchors) = axis_geometry(limits, intervals)?;
        let stroke = self.build_stroke3d(
            &points,
            Stroke3dStyle {
                width_px: 2.,
                rgb_srgb: rgb,
                appearance: LineAppearance::default(),
                projected_bounds: [[-0.125, 0.125]; 2],
            },
        )?;
        self.axes3d = Some(ResidentAxes { stroke, anchors });
        Ok(())
    }

    /// Remove the axes without changing the last submitted frame.
    pub fn remove_axes3d(&mut self) -> bool {
        self.axes3d.take().is_some()
    }

    /// Project the visible axis title anchors using the same bounds as the scene.
    /// Anchors outside the viewport or behind the camera are omitted.
    pub fn axis3d_labels(&self, request: Camera3dRequest) -> Result<Vec<Axis3dLabel>, RenderError> {
        let camera = solve_camera3d(request)
            .map_err(|e| RenderError::Line3d(format!("axis label camera: {e:?}")))?;
        Ok(self
            .axes3d
            .iter()
            .flat_map(|a| a.anchors)
            .filter_map(|(axis, xyz)| {
                let [x, y, _] = divide_clip(camera.project_homogeneous(xyz)?, 1e-5)?;
                if !(-0.125..0.125).contains(&x) || !(-0.125..0.125).contains(&y) {
                    return None;
                }
                Some(Axis3dLabel {
                    axis,
                    pixel: [
                        ((0.5 + 4. * x) * f64::from(self.width)) as f32,
                        ((0.5 - 4. * y) * f64::from(self.height)) as f32,
                    ],
                })
            })
            .collect())
    }
}

pub(crate) type AxisAnchors = [(char, [f64; 3]); 3];
pub(crate) fn axis_geometry(
    limits: [[f64; 2]; 3],
    intervals: u32,
) -> Result<(Vec<[f64; 3]>, AxisAnchors), RenderError> {
    let origin = limits.map(|v| v[0]);
    let spans = limits.map(|[a, b]| b - a);
    if !(1..=32).contains(&intervals) || spans.iter().any(|&span| !span.is_finite() || span == 0.) {
        return Err(RenderError::Line3d(
            "invalid 3D axis limits or tick interval count".into(),
        ));
    }
    let mut points = Vec::new();
    let mut segment = |start, end| -> Result<(), RenderError> {
        if [start, end]
            .into_iter()
            .flatten()
            .any(|v: f64| !v.is_finite())
        {
            return Err(RenderError::Line3d(
                "3D axis tick exceeds finite limits".into(),
            ));
        }
        points.extend([start, end, [f64::NAN; 3]]);
        Ok(())
    };
    let mut anchors = [('X', origin), ('Y', origin), ('Z', origin)];
    for (i, (_, anchor)) in anchors.iter_mut().enumerate() {
        let mut end = origin;
        end[i] = limits[i][1];
        segment(origin, end)?;
        *anchor = end;
        let cross = (i + 1) % 3;
        for tick in 1..=intervals {
            let mut at = origin;
            at[i] += spans[i] * (f64::from(tick) / f64::from(intervals));
            let mut tip = at;
            tip[cross] -= 0.035 * spans[cross];
            segment(at, tip)?;
        }
    }
    points.pop();
    Ok((points, anchors))
}
