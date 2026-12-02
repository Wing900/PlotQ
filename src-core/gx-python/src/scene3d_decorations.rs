//! Native camera queries, viewport conversion and 3D axis decoration assembly.
use crate::rendering::{required, rgba, style, value};
use matplotlib_gx_core::{
    render::{
        backends::scene3d::Scene3dChange,
        primitives::{
            stroke::{LineAppearance, projected3d::Stroke3dStyle},
            text::{TextLabelId, resident::OverlayLabel},
        },
    },
    solve::camera3d::{
        Camera3d, Camera3dRequest, DecorationMetrics3d, solve_axis_decorations3d, solve_camera3d,
        solve_viewport3d,
    },
    text::TextService,
};
use pyo3::{
    prelude::*,
    types::{PyDict, PyList},
};

pub(crate) struct CameraQuery3d {
    pub matrix: [[f64; 4]; 4],
    pub inverse: [[f64; 4]; 4],
    pub basis: [[f64; 3]; 3],
}

pub(crate) struct SceneDecorationSolution {
    pub bounds: [[f64; 2]; 2],
    pub clip: [u32; 4],
    pub query: CameraQuery3d,
    pub labels: Vec<OverlayLabel>,
    pub triad: Option<Scene3dChange>,
    pub axes_enabled: bool,
}

fn query(
    camera: &Camera3d,
    request: Camera3dRequest,
    stored_box_aspect: [f64; 3],
) -> PyResult<CameraQuery3d> {
    use matplotlib_gx_core::solve::{
        camera3d::standard::{StandardCamera3dRequest, standard_view_basis},
        scale::{Scale, builtin::BuiltinTransform},
    };
    let basis = standard_view_basis(StandardCamera3dRequest {
        limits: request.limits,
        scales: [BuiltinTransform::Separable(Scale::Linear); 3],
        stored_box_aspect,
        vertical_axis: 2,
        angles: [request.elev_deg, request.azim_deg, request.roll_deg],
        distance: request.distance,
        projection: request.projection,
    })
    .map_err(|e| value(format!("camera basis: {e:?}")))?;
    Ok(CameraQuery3d {
        matrix: camera.data_to_clip_matrix(),
        inverse: camera
            .inverse_matrix()
            .map_err(|e| value(format!("camera inverse: {e:?}")))?,
        basis,
    })
}

pub(crate) fn solve(
    description: &Bound<'_, PyDict>,
    request: Camera3dRequest,
    target: [u32; 2],
    dpi: f64,
    first_label: u32,
    service: &mut TextService,
) -> PyResult<SceneDecorationSolution> {
    let camera = solve_camera3d(request).map_err(|e| value(format!("camera: {e:?}")))?;
    let camera_declaration = required(description, "camera")?.cast_into::<PyDict>()?;
    let stored_box_aspect =
        if let Some(aspect) = camera_declaration.get_item("normalized_box_aspect")? {
            aspect.extract()?
        } else {
            matplotlib_gx_core::solve::camera3d::standard::normalize_box_aspect(
                Some(request.box_aspect),
                request.zoom,
                2,
            )
            .map_err(|e| value(format!("camera aspect: {e:?}")))?
        };
    let query = query(&camera, request, stored_box_aspect)?;
    let Some(viewport) = description.get_item("viewport_input")? else {
        // The old native ABI already supplies bounds/clip; it forwards the same
        // native camera and frame protocol without frontend computation.
        return Ok(SceneDecorationSolution {
            bounds: required(description, "bounds")?.extract()?,
            clip: required(description, "clip")?.extract()?,
            query,
            labels: Vec::new(),
            triad: None,
            axes_enabled: false,
        });
    };
    let viewport = viewport.cast_into::<PyDict>()?;
    let solved = solve_viewport3d(
        required(&viewport, "axes")?.extract()?,
        required(&viewport, "projected")?.extract()?,
        target,
    )
    .map_err(|e| value(format!("viewport: {e:?}")))?;
    let axes = required(description, "axes_decorations")?.cast_into::<PyDict>()?;
    let enabled: bool = required(&axes, "enabled")?.extract()?;
    let dirty: bool = required(&axes, "dirty")?.extract()?;
    let mut metrics = [None; 3];
    let mut labels = Vec::new();
    let mut axis_indices = Vec::new();
    if enabled && solved.on_target {
        for item in required(&axes, "labels")?.cast_into::<PyList>()?.iter() {
            let item = item.cast_into::<PyDict>()?;
            let axis: usize = required(&item, "axis")?.extract()?;
            if axis >= 3 || metrics[axis].is_some() {
                return Err(value("invalid/repeated 3D axis label"));
            }
            let text: String = required(&item, "text")?.extract()?;
            let size: f64 = required(&item, "size")?.extract()?;
            let color = rgba(&item)?;
            let measured = service.measure(&text, style(size, dpi)).map_err(value)?;
            let m = &measured.shaped.metrics;
            metrics[axis] = Some(DecorationMetrics3d {
                width: m.advance_px,
                height: m.ink.map_or(0.0, |ink| ink.height()),
            });
            let index = first_label
                .checked_add(u32::try_from(labels.len()).map_err(value)?)
                .ok_or_else(|| value("label count overflow"))?;
            labels.push(OverlayLabel {
                id: TextLabelId::new(index, 0),
                shaped: measured.shaped,
                pen_x: 0.0,
                baseline_y: 0.0,
                color: color.map(|v| (v * 255.0).round() as u8),
                clip: None,
                painter_rank: 0,
                rotation: matplotlib_gx_core::text::TextRotation::Quarter(0),
            });
            axis_indices.push(axis);
        }
    }
    let decorations = solve_axis_decorations3d(
        &camera,
        request.limits,
        solved.bounds,
        target.map(f64::from),
        metrics,
    )
    .map_err(|e| value(format!("3D decorations: {e:?}")))?;
    for (label, axis) in labels.iter_mut().zip(axis_indices) {
        let [x, y] = decorations[axis]
            .label_position
            .ok_or_else(|| value("missing native label position"))?;
        label.pen_x = x;
        label.baseline_y = y;
    }
    let triad = if enabled && dirty {
        let mut points = Vec::with_capacity(8);
        for (axis, decoration) in decorations.iter().enumerate() {
            if axis > 0 {
                points.push([f64::NAN; 3]);
            }
            points.extend_from_slice(&decoration.segment);
        }
        Some(Scene3dChange::Line {
            id: 0,
            points: Some(points),
            style: Stroke3dStyle {
                width_px: (0.8 * dpi / 72.0) as f32,
                rgb_srgb: [0.25; 3],
                appearance: LineAppearance::default(),
                projected_bounds: [[-0.125, 0.125]; 2],
            },
        })
    } else {
        None
    };
    Ok(SceneDecorationSolution {
        bounds: solved.bounds,
        clip: solved.clip,
        query,
        labels,
        triad,
        axes_enabled: enabled,
    })
}
