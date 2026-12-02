use super::*;
use numpy::{IntoPyArray, PyArray1};

#[pyclass(module = "matplotlib_gx._native")]
pub(crate) struct Normalized {
    values: Vec<Lookup>,
    precision: Precision,
    integer: bool,
    query: Option<Py<PyAny>>,
    mask_query: Option<Py<PyArray1<bool>>>,
}

impl Normalized {
    pub(super) fn samples(samples: Vec<Sample>, empty_precision: Precision) -> Self {
        let precision = samples
            .first()
            .map_or(empty_precision, |sample| sample.precision);
        Self {
            values: samples.into_iter().map(Lookup::Normalized).collect(),
            precision,
            integer: false,
            query: None,
            mask_query: None,
        }
    }

    pub(super) fn create(
        source: &Source,
        config: &Bound<'_, PyDict>,
        inverse: bool,
        scalar: bool,
    ) -> PyResult<Self> {
        let spec = norm(config)?;
        if inverse && (spec.vmin.is_none() || spec.vmax.is_none()) {
            return Err(color_error(ColorError::MissingLimits));
        }
        let resolved = if inverse
            && matches!(
                spec.kind,
                NormKind::Linear
                    | NormKind::Centered { .. }
                    | NormKind::Power { .. }
                    | NormKind::TwoSlope { .. }
            ) {
            matplotlib_gx_core::color::ResolvedNorm {
                vmin: spec.vmin.unwrap_or(0.),
                vmax: spec.vmax.unwrap_or(0.),
                limits: (spec.vmin, spec.vmax),
                spec: spec.clone(),
            }
        } else {
            spec.resolve(&source.samples).map_err(color_error)?
        };
        if inverse {
            resolved
                .inverse(
                    Sample {
                        value: 0.,
                        masked: false,
                        precision: source.precision,
                    },
                    scalar,
                )
                .map_err(color_error)?;
        }
        let values = source
            .samples
            .iter()
            .map(|&sample| {
                if inverse {
                    resolved.inverse(sample, scalar).map(Lookup::Normalized)
                } else {
                    Ok(resolved.map(sample))
                }
            })
            .collect::<Result<Vec<_>, _>>()
            .map_err(color_error)?;
        let integer = !inverse && matches!(spec.kind, NormKind::Boundary { .. });
        let precision = values
            .first()
            .and_then(|sample| match sample {
                Lookup::Normalized(sample) => Some(sample.precision),
                _ => None,
            })
            .unwrap_or_else(|| {
                let sample = Sample {
                    value: 0.5,
                    masked: false,
                    precision: source.precision,
                };
                if inverse {
                    resolved
                        .inverse(sample, scalar)
                        .map_or(source.precision, |sample| sample.precision)
                } else {
                    match resolved.map(sample) {
                        Lookup::Normalized(sample) => sample.precision,
                        _ => source.precision,
                    }
                }
            });
        Ok(Self {
            values,
            precision,
            integer,
            query: None,
            mask_query: None,
        })
    }
}

#[pymethods]
impl Normalized {
    fn len(&self) -> usize {
        self.values.len()
    }

    fn query_values<'py>(&mut self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        if self.query.is_none() {
            let number = |value: &Lookup| match value {
                Lookup::Normalized(v) => v.value,
                Lookup::Index { value, .. } => *value as f64,
            };
            self.query = Some(if self.integer {
                self.values
                    .iter()
                    .map(|v| number(v) as i16)
                    .collect::<Vec<_>>()
                    .into_pyarray(py)
                    .into_any()
                    .unbind()
            } else {
                match self.precision {
                    Precision::F16 => self
                        .values
                        .iter()
                        .map(|v| Float16::from_f64(number(v)))
                        .collect::<Vec<_>>()
                        .into_pyarray(py)
                        .into_any()
                        .unbind(),
                    Precision::F32 => self
                        .values
                        .iter()
                        .map(|v| number(v) as f32)
                        .collect::<Vec<_>>()
                        .into_pyarray(py)
                        .into_any()
                        .unbind(),
                    Precision::F64 => self
                        .values
                        .iter()
                        .map(number)
                        .collect::<Vec<_>>()
                        .into_pyarray(py)
                        .into_any()
                        .unbind(),
                }
            });
        }
        Ok(self
            .query
            .as_ref()
            .ok_or_else(|| error("missing normalization query"))?
            .bind(py)
            .clone())
    }

    fn query_mask<'py>(&mut self, py: Python<'py>) -> Bound<'py, PyArray1<bool>> {
        self.mask_query
            .get_or_insert_with(|| {
                self.values
                    .iter()
                    .map(|sample| match sample {
                        Lookup::Normalized(sample) => sample.masked,
                        Lookup::Index { masked, .. } => *masked,
                    })
                    .collect::<Vec<_>>()
                    .into_pyarray(py)
                    .unbind()
            })
            .bind(py)
            .clone()
    }

    fn has_mask(&self) -> bool {
        self.values.iter().any(|sample| match sample {
            Lookup::Normalized(sample) => sample.masked,
            Lookup::Index { masked, .. } => *masked,
        })
    }
}

pub(super) fn lookup<'py>(
    py: Python<'py>,
    source: &Source,
    lut: PyReadonlyArray2<'py, f64>,
    alpha: PyReadonlyArrayDyn<'py, f64>,
    bytes: bool,
) -> PyResult<(Bound<'py, PyAny>, Bound<'py, PyArray1<bool>>)> {
    let rows = lut.as_array();
    if rows.ncols() != 4 {
        return Err(error("colormap requires four-channel rows"));
    }
    let lut = ColorLut::new(
        rows.rows()
            .into_iter()
            .map(|r| [r[0], r[1], r[2], r[3]])
            .collect(),
    )
    .map_err(color_error)?;
    let values: Vec<Lookup> = source
        .samples
        .iter()
        .enumerate()
        .map(|(i, &sample)| {
            if let Some(indices) = &source.indices {
                Lookup::Index {
                    value: indices[i],
                    masked: sample.masked,
                }
            } else {
                Lookup::Normalized(sample)
            }
        })
        .collect();
    let alpha: Vec<f64> = alpha.as_array().iter().copied().collect();
    let bad = ColorLut::bad_mask(&values).into_pyarray(py);
    let rgba = if bytes {
        let colors = lut.map_bytes(&values, &alpha).map_err(color_error)?;
        let flat = colors.into_iter().flatten().collect::<Vec<_>>();
        PyArray2::from_owned_array(
            py,
            numpy::ndarray::Array2::from_shape_vec((values.len(), 4), flat).map_err(error)?,
        )
        .into_any()
    } else {
        let colors = lut.map(&values, &alpha).map_err(color_error)?;
        let flat = colors.into_iter().flatten().collect::<Vec<_>>();
        PyArray2::from_owned_array(
            py,
            numpy::ndarray::Array2::from_shape_vec((values.len(), 4), flat).map_err(error)?,
        )
        .into_any()
    };
    Ok((rgba, bad))
}
