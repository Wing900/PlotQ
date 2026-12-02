use super::*;
use crate::solve::scale::AxisTransform;

/// Solve all arrows in one native batch, retaining source slots and masks.
pub fn solve_quiver(request: QuiverRequest<'_>) -> Result<QuiverGeometry, QuiverError> {
    validate(request)?;
    let n = request.xy.len();
    let transform_scale = dots_per_unit(request.style.units, request.view);
    let span = request.view.axes_size[0] / transform_scale;
    let width = request
        .style
        .width
        .unwrap_or(0.06 * span / (n as f64).sqrt().clamp(8.0, 25.0));
    let project = Projection::new(request.view.data_transform)?;
    let need_projection =
        matches!(request.angles, Angles::Xy) || request.style.scale_units == Some(Units::Xy);
    let epsilon =
        if matches!(request.angles, Angles::Xy) && request.style.scale_units == Some(Units::Xy) {
            1.0
        } else {
            request.view.data_extent_max * 0.001
        };
    let mut samples = Vec::new();
    samples
        .try_reserve(n)
        .map_err(|_| QuiverError::Allocation)?;
    let mut sum = 0.0;
    let mut valid_count = 0;
    for i in 0..n {
        let (u, masked_u) = sample(request.u, i);
        let (v, masked_v) = sample(request.v, i);
        let masked_color = request.color.is_some_and(|c| sample(c, i).1);
        let masked = masked_u || masked_v || masked_color;
        let mut angle = v.atan2(u);
        let mut projected_length = f64::NAN;
        if need_projection {
            let xy = request.xy[i];
            let start = project.map(xy);
            let end = project.map([xy[0] + epsilon * u, xy[1] + epsilon * v]);
            let delta = [end[0] - start[0], end[1] - start[1]];
            angle = delta[1].atan2(delta[0]);
            projected_length = delta[0].hypot(delta[1]) / epsilon;
        }
        let magnitude = if !matches!(request.angles, Angles::Degrees(_))
            && request.style.scale_units == Some(Units::Xy)
        {
            projected_length
        } else {
            u.hypot(v)
        };
        let theta = match request.angles {
            Angles::Xy => angle,
            Angles::Uv => v.atan2(u),
            Angles::Degrees(degrees) => {
                // Upstream _make_verts overwrites `angles` with projected
                // radians when explicit degrees use scale_units='xy'.
                let value = if need_projection {
                    angle
                } else {
                    if sample(degrees, i).1 {
                        0.0
                    } else {
                        sample(degrees, i).0
                    }
                };
                let radians = value * (std::f64::consts::PI / 180.0);
                if radians.is_finite() { radians } else { 0.0 }
            }
        };
        if !masked {
            sum += magnitude;
            valid_count += 1;
        }
        samples.push((magnitude, theta, masked));
    }
    let width_per_length = request.style.scale_units.map_or(1.0, |units| {
        let dots = if units == Units::Xy {
            1.0
        } else {
            dots_per_unit(units, request.view)
        };
        dots / transform_scale
    });
    let scale = request.style.scale.unwrap_or_else(|| {
        let mean = sum / valid_count as f64;
        1.8 * mean * (n as f64).sqrt().max(10.0) / span * width_per_length
    });
    let length_factor = width_per_length / (scale * width);
    let mut arrows = Vec::new();
    arrows.try_reserve(n).map_err(|_| QuiverError::Allocation)?;
    let [a, b, c, d, e, f] = request.view.offset_transform;
    for (i, (magnitude, theta, masked)) in samples.into_iter().enumerate() {
        let (mut vertices, dot) = arrows::horizontal(magnitude * length_factor, request.style);
        let (sin, cos) = theta.sin_cos();
        for point in &mut vertices {
            let [x, y] = *point;
            *point = [(x * cos - y * sin) * width, (x * sin + y * cos) * width];
        }
        let [x, y] = request.offsets[i];
        let offset = [a * x + c * y + e, b * x + d * y + f];
        let visible = !masked
            && vertices.iter().all(|p| {
                (p[0] * transform_scale + offset[0]).is_finite()
                    && (p[1] * transform_scale + offset[1]).is_finite()
            });
        arrows.push(QuiverArrow {
            vertices,
            offset,
            visible,
            dot,
        });
    }
    Ok(QuiverGeometry {
        arrows,
        scale,
        width,
        pixels_per_unit: transform_scale,
    })
}

fn sample(component: Component<'_>, index: usize) -> (f64, bool) {
    let value = component.values[if component.values.len() == 1 {
        0
    } else {
        index
    }];
    let masked = !value.is_finite()
        || component
            .mask
            .is_some_and(|mask| mask[if mask.len() == 1 { 0 } else { index }]);
    (if masked { 1.0 } else { value }, masked)
}

fn dots_per_unit(units: Units, view: QuiverView) -> f64 {
    match units {
        Units::X => view.axes_size[0] / view.view_span[0],
        Units::Y => view.axes_size[1] / view.view_span[1],
        Units::Xy => {
            view.axes_size[0].hypot(view.axes_size[1]) / view.view_span[0].hypot(view.view_span[1])
        }
        Units::Width => view.axes_size[0],
        Units::Height => view.axes_size[1],
        Units::Dots => 1.0,
        Units::Inches => view.dpi,
    }
}

struct Projection {
    scales: [Scale; 2],
    clip: [bool; 2],
    affine: [[f64; 2]; 2],
}

impl Projection {
    fn new(input: DataTransform) -> Result<Self, QuiverError> {
        let make = |axis: usize| {
            let scale = input.scales[axis];
            let limits = input.limits[axis];
            let low = scale
                .forward(limits.min())
                .map_err(|_| QuiverError::Invalid("scale limits"))?;
            let high = scale
                .forward(limits.max())
                .map_err(|_| QuiverError::Invalid("scale limits"))?;
            AxisTransform::new(
                Scale::Linear,
                AxisRange::new(low, high).map_err(|_| QuiverError::Invalid("scale limits"))?,
                input.display[axis],
            )
            .and_then(AxisTransform::affine_coefficients)
            .map_err(|_| QuiverError::Invalid("data transform"))
        };
        Ok(Self {
            scales: input.scales,
            clip: input.log_clip,
            affine: [make(0)?, make(1)?],
        })
    }

    fn map(&self, point: Point2) -> Point2 {
        std::array::from_fn(|axis| {
            let value = if matches!(self.scales[axis], Scale::Log(_))
                && point[axis] <= 0.0
                && self.clip[axis]
            {
                -1000.0
            } else {
                self.scales[axis].forward(point[axis]).unwrap_or(f64::NAN)
            };
            value * self.affine[axis][0] + self.affine[axis][1]
        })
    }
}

fn validate(request: QuiverRequest<'_>) -> Result<(), QuiverError> {
    let n = request.xy.len();
    let length_ok = |length| length == n || length == 1;
    for component in [Some(request.u), Some(request.v), request.color]
        .into_iter()
        .flatten()
    {
        if !length_ok(component.values.len()) || component.mask.is_some_and(|m| !length_ok(m.len()))
        {
            return Err(QuiverError::Invalid("component length"));
        }
    }
    if request.offsets.len() != n {
        return Err(QuiverError::Invalid("offset length"));
    }
    if let Angles::Degrees(degrees) = request.angles
        && (!length_ok(degrees.values.len()) || degrees.mask.is_some_and(|m| !length_ok(m.len())))
    {
        return Err(QuiverError::Invalid("angle length"));
    }
    if !request
        .view
        .axes_size
        .iter()
        .all(|v| v.is_finite() && *v > 0.0)
        || !request.view.dpi.is_finite()
        || request.view.dpi <= 0.0
        || !request
            .view
            .view_span
            .iter()
            .all(|v| v.is_finite() && *v != 0.0)
    {
        return Err(QuiverError::Invalid("view extent or dpi"));
    }
    Ok(())
}
