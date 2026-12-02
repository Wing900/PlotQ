use super::*;
use matplotlib_gx_core::solve::{AxisRange, scale::Scale};
use numpy::{PyReadonlyArray2, PyReadonlyArrayDyn, PyUntypedArrayMethods};

pub(super) fn value<'py>(d: &Bound<'py, PyDict>, key: &str) -> PyResult<Bound<'py, PyAny>> {
    d.get_item(key)?
        .ok_or_else(|| error(format!("missing quiver {key}")))
}

#[derive(Default)]
pub(super) struct Source {
    pub xy: Vec<[f64; 2]>,
    pub offsets: Vec<[f64; 2]>,
    pub u: Vec<f64>,
    pub v: Vec<f64>,
    pub mask: Vec<bool>,
    pub angles: Vec<f64>,
    pub angle_mask: Vec<bool>,
    pub angle_mode: String,
}
impl Source {
    pub fn read(d: &Bound<'_, PyDict>) -> PyResult<Self> {
        Ok(Self {
            xy: points(&value(d, "xy")?)?,
            offsets: points(&value(d, "offsets")?)?,
            u: numbers(&value(d, "u")?)?,
            v: numbers(&value(d, "v")?)?,
            mask: mask(&value(d, "mask")?)?,
            angles: numbers(&value(d, "angles")?)?,
            angle_mask: mask(&value(d, "angle_mask")?)?,
            angle_mode: value(d, "angle_mode")?.extract()?,
        })
    }
    pub fn solve(&self, p: Params) -> PyResult<QuiverGeometry> {
        let angles = match self.angle_mode.as_str() {
            "uv" => Angles::Uv,
            "xy" => Angles::Xy,
            "degrees" => Angles::Degrees(Component {
                values: &self.angles,
                mask: Some(&self.angle_mask),
            }),
            _ => return Err(error("invalid quiver angles")),
        };
        solve_quiver(QuiverRequest {
            xy: &self.xy,
            offsets: &self.offsets,
            u: Component {
                values: &self.u,
                mask: Some(&self.mask),
            },
            v: Component {
                values: &self.v,
                mask: Some(&self.mask),
            },
            color: None,
            angles,
            style: p.style,
            view: p.view,
        })
        .map_err(error)
    }
}

#[derive(Clone, Copy)]
pub(super) struct Params {
    pub style: QuiverStyle,
    pub view: QuiverView,
}
impl Params {
    pub fn read(d: &Bound<'_, PyDict>) -> PyResult<Self> {
        let limits: [[f64; 2]; 2] = value(d, "limits")?.extract()?;
        let display: [[f64; 2]; 2] = value(d, "display")?.extract()?;
        let bases: [Option<f64>; 2] = value(d, "bases")?.extract()?;
        let mut ranges = [AxisRange::new(0.0, 1.0).map_err(error)?; 2];
        let mut displays = ranges;
        let mut scales = [Scale::Linear; 2];
        for i in 0..2 {
            ranges[i] = AxisRange::new(limits[i][0], limits[i][1]).map_err(error)?;
            displays[i] = AxisRange::new(display[i][0], display[i][1]).map_err(error)?;
            scales[i] = bases[i]
                .map(Scale::log)
                .transpose()
                .map_err(error)?
                .unwrap_or(Scale::Linear);
        }
        let unit: String = value(d, "units")?.extract()?;
        let scale_unit: Option<String> = value(d, "scale_units")?.extract()?;
        let pivot: String = value(d, "pivot")?.extract()?;
        let head: [f64; 5] = value(d, "head")?.extract()?;
        Ok(Self {
            style: QuiverStyle {
                scale: value(d, "scale")?.extract()?,
                width: value(d, "width")?.extract()?,
                units: units(&unit)?,
                scale_units: scale_unit.as_deref().map(units).transpose()?,
                pivot: match pivot.as_str() {
                    "tail" => Pivot::Tail,
                    "middle" | "mid" => Pivot::Middle,
                    "tip" => Pivot::Tip,
                    _ => return Err(error("invalid pivot")),
                },
                headwidth: head[0],
                headlength: head[1],
                headaxislength: head[2],
                minshaft: head[3],
                minlength: head[4],
            },
            view: QuiverView {
                data_transform: DataTransform {
                    scales,
                    limits: ranges,
                    display: displays,
                    log_clip: value(d, "log_clip")?.extract()?,
                },
                offset_transform: value(d, "offset_transform")?.extract()?,
                axes_size: value(d, "axes_size")?.extract()?,
                view_span: [limits[0][1] - limits[0][0], limits[1][1] - limits[1][0]],
                data_extent_max: value(d, "data_extent_max")?.extract()?,
                dpi: value(d, "dpi")?.extract()?,
            },
        })
    }
}
fn units(s: &str) -> PyResult<Units> {
    Ok(match s {
        "x" => Units::X,
        "y" => Units::Y,
        "xy" => Units::Xy,
        "width" => Units::Width,
        "height" => Units::Height,
        "dots" => Units::Dots,
        "inches" => Units::Inches,
        _ => return Err(error("invalid quiver units")),
    })
}

#[derive(Clone, PartialEq)]
pub(super) struct Appearance {
    faces: Vec<[f64; 4]>,
    edges: Vec<[f64; 4]>,
    widths: Vec<f64>,
}
impl Appearance {
    pub fn read(d: &Bound<'_, PyDict>) -> PyResult<Self> {
        let linestyles: Vec<(f64, Option<Vec<f64>>)> = value(d, "linestyles")?.extract()?;
        if linestyles.iter().any(|(_, dash)| dash.is_some()) {
            return Err(error("GX Quiver excludes dashed boundaries"));
        }
        let result = Self {
            faces: colors(&value(d, "faces")?)?,
            edges: colors(&value(d, "edges")?)?,
            widths: numbers(&value(d, "widths")?)?,
        };
        if result.widths.iter().any(|v| !v.is_finite() || *v < 0.0) {
            return Err(error("invalid quiver linewidth"));
        }
        if mask(&value(d, "antialiased")?)?.iter().any(|v| !*v) {
            return Err(error("GX Quiver requires antialiasing"));
        }
        Ok(result)
    }
    pub fn at(&self, i: usize, visible: bool) -> ([u8; 4], [f64; 4], f64) {
        if !visible {
            return ([0; 4], [0.0; 4], 0.0);
        }
        let face = if self.faces.is_empty() {
            [0; 4]
        } else {
            self.faces[i % self.faces.len()].map(|v| (v * 255.0).round_ties_even() as u8)
        };
        let edge = if self.edges.is_empty() {
            [0.0; 4]
        } else {
            self.edges[i % self.edges.len()]
        };
        let width = if self.widths.is_empty() {
            0.0
        } else {
            self.widths[i % self.widths.len()]
        };
        (face, edge, width)
    }
    pub fn visibility_changes(&self, next: &Self, geometry: &QuiverGeometry) -> bool {
        geometry.arrows.iter().enumerate().any(|(i, a)| {
            let (f, e, w) = self.at(i, a.visible);
            let (nf, ne, nw) = next.at(i, a.visible);
            (f[3] > 0) != (nf[3] > 0) || (e[3] > 0.0 && w > 0.0) != (ne[3] > 0.0 && nw > 0.0)
        })
    }
}
fn numbers(a: &Bound<'_, PyAny>) -> PyResult<Vec<f64>> {
    let a = a.extract::<PyReadonlyArrayDyn<'_, f64>>()?;
    let mut v = Vec::new();
    v.try_reserve_exact(a.len())
        .map_err(|_| PyMemoryError::new_err("quiver numeric allocation"))?;
    v.extend(a.as_array().iter().copied());
    Ok(v)
}
fn mask(a: &Bound<'_, PyAny>) -> PyResult<Vec<bool>> {
    if let Ok(v) = a.extract::<bool>() {
        return Ok(vec![v]);
    }
    let a = a.extract::<PyReadonlyArrayDyn<'_, bool>>()?;
    let mut v = Vec::new();
    v.try_reserve_exact(a.len())
        .map_err(|_| PyMemoryError::new_err("quiver mask allocation"))?;
    v.extend(a.as_array().iter().copied());
    Ok(v)
}
fn points(a: &Bound<'_, PyAny>) -> PyResult<Vec<[f64; 2]>> {
    let a = a.extract::<PyReadonlyArray2<'_, f64>>()?;
    if a.shape()[1] != 2 {
        return Err(error("quiver points require (N,2)"));
    }
    let mut v = Vec::new();
    v.try_reserve_exact(a.shape()[0])
        .map_err(|_| PyMemoryError::new_err("quiver points allocation"))?;
    v.extend(a.as_array().outer_iter().map(|r| [r[0], r[1]]));
    Ok(v)
}
fn colors(a: &Bound<'_, PyAny>) -> PyResult<Vec<[f64; 4]>> {
    let a = a.extract::<PyReadonlyArray2<'_, f64>>()?;
    if a.shape()[1] != 4 {
        return Err(error("quiver colors require (N,4)"));
    }
    let mut v = Vec::new();
    v.try_reserve_exact(a.shape()[0])
        .map_err(|_| PyMemoryError::new_err("quiver colors allocation"))?;
    for row in a.as_array().outer_iter() {
        let c = [row[0], row[1], row[2], row[3]];
        if c.iter().any(|v| !v.is_finite() || !(0.0..=1.0).contains(v)) {
            return Err(error("invalid quiver RGBA"));
        }
        v.push(c);
    }
    Ok(v)
}
