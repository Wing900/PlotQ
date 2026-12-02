//! CPU-owned ScalarMappable computation, independent of rendering sessions.
mod normalization;
mod rgb;
use matplotlib_gx_core::color::{
    ColorError, ColorLut, Float16, Lookup, NormKind, NormSpec, Precision, Sample,
};
use numpy::{PyArray2, PyReadonlyArray2, PyReadonlyArrayDyn};
use pyo3::{
    exceptions::{PyTypeError, PyValueError, PyZeroDivisionError},
    prelude::*,
    types::PyDict,
};
use std::sync::Arc;

fn error(value: impl std::fmt::Display) -> PyErr {
    PyValueError::new_err(value.to_string())
}
fn color_error(value: ColorError) -> PyErr {
    if value == ColorError::Unscaled {
        PyTypeError::new_err(value.to_string())
    } else if value == ColorError::ZeroDivision {
        PyZeroDivisionError::new_err(value.to_string())
    } else {
        error(value)
    }
}

/// Shared scalar declaration decoding for the resident GPU image path.
#[cfg(feature = "render")]
pub(crate) fn image_scalars(
    data: &Bound<'_, PyAny>,
    mask: &Bound<'_, PyAny>,
) -> PyResult<Vec<f32>> {
    Source::read(data, mask)?
        .samples
        .into_iter()
        .map(|sample| {
            let value = if sample.masked {
                f32::NAN
            } else {
                sample.value as f32
            };
            if value.is_infinite() {
                Err(error("image scalar must be finite or a NaN mask sentinel"))
            } else {
                Ok(value)
            }
        })
        .collect()
}

#[cfg(feature = "render")]
pub(crate) fn has_mask(mask: &Bound<'_, PyAny>) -> PyResult<bool> {
    if let Ok(value) = mask.extract::<bool>() {
        return Ok(value);
    }
    Ok(mask
        .extract::<PyReadonlyArrayDyn<'_, bool>>()?
        .as_array()
        .iter()
        .any(|value| *value))
}
fn required<'py>(dict: &Bound<'py, PyDict>, key: &str) -> PyResult<Bound<'py, PyAny>> {
    dict.get_item(key)?
        .ok_or_else(|| error(format!("missing scalar color {key}")))
}

struct Source {
    samples: Vec<Sample>,
    indices: Option<Vec<i128>>,
    precision: Precision,
}
impl Source {
    fn read(data: &Bound<'_, PyAny>, mask: &Bound<'_, PyAny>) -> PyResult<Self> {
        let mut samples = Vec::new();
        let mut indices = None;
        let mut precision = Precision::F64;
        macro_rules! floats {
            ($type:ty, $precision:expr) => {
                if let Ok(array) = data.extract::<PyReadonlyArrayDyn<'_, $type>>() {
                    precision = $precision;
                    samples.extend(array.as_array().iter().map(|&v| Sample {
                        value: v as f64,
                        masked: false,
                        precision: $precision,
                    }));
                    true
                } else {
                    false
                }
            };
        }
        macro_rules! integers {
            ($type:ty, $precision:expr) => {
                if let Ok(array) = data.extract::<PyReadonlyArrayDyn<'_, $type>>() {
                    precision = $precision;
                    let values = array.as_array();
                    indices = Some(values.iter().map(|&v| v as i128).collect());
                    samples.extend(values.iter().map(|&v| Sample {
                        value: $precision.round((v as i128) as f64),
                        masked: false,
                        precision: $precision,
                    }));
                    true
                } else {
                    false
                }
            };
        }
        let half = if let Ok(array) = data.extract::<PyReadonlyArrayDyn<'_, Float16>>() {
            precision = Precision::F16;
            samples.extend(array.as_array().iter().map(|&value| Sample {
                value: value.to_f64(),
                masked: false,
                precision: Precision::F16,
            }));
            true
        } else {
            false
        };
        let accepted = half
            || floats!(f64, Precision::F64)
            || floats!(f32, Precision::F32)
            || integers!(i64, Precision::F64)
            || integers!(u64, Precision::F64)
            || integers!(i32, Precision::F64)
            || integers!(u32, Precision::F64)
            || integers!(i16, Precision::F32)
            || integers!(u16, Precision::F32)
            || integers!(i8, Precision::F32)
            || integers!(u8, Precision::F32)
            || integers!(bool, Precision::F32);
        if !accepted {
            return Err(error(
                "scalar colors require a supported real numeric ndarray dtype",
            ));
        }
        if let Ok(mask) = mask.extract::<bool>() {
            for sample in &mut samples {
                sample.masked = mask;
            }
        } else {
            let mask = mask.extract::<PyReadonlyArrayDyn<'_, bool>>()?;
            let mask = mask.as_array();
            if mask.len() != samples.len() {
                return Err(error("scalar color mask length mismatch"));
            }
            for (sample, masked) in samples.iter_mut().zip(mask.iter()) {
                sample.masked = *masked;
            }
        }
        Ok(Self {
            samples,
            indices,
            precision,
        })
    }
}

fn norm(dict: &Bound<'_, PyDict>) -> PyResult<NormSpec> {
    let kind: String = required(dict, "kind")?.extract()?;
    let number = |name: &str| -> PyResult<f64> { required(dict, name)?.extract() };
    let kind = match kind.as_str() {
        "linear" => NormKind::Linear,
        "centered" => NormKind::Centered {
            center: number("center")?,
        },
        "two_slope" => NormKind::TwoSlope {
            center: number("center")?,
        },
        "power" => NormKind::Power {
            gamma: number("gamma")?,
        },
        "log" => NormKind::Log,
        "log_base" => NormKind::LogBase {
            base: number("base")?,
            nonpositive_clip: required(dict, "nonpositive_clip")?.extract()?,
            masked_input: required(dict, "masked_input")?.extract()?,
        },
        "logit" => NormKind::Logit {
            nonpositive_clip: required(dict, "nonpositive_clip")?.extract()?,
            masked_input: required(dict, "masked_input")?.extract()?,
        },
        "scaled_identity" => NormKind::ScaledIdentity,
        "symlog" => NormKind::SymLog {
            base: number("base")?,
            threshold: number("threshold")?,
            scale: number("scale")?,
        },
        "asinh" => NormKind::Asinh {
            width: number("width")?,
        },
        "identity" => NormKind::Identity,
        "boundary" => NormKind::Boundary {
            edges: required(dict, "edges")?.extract()?,
            colors: required(dict, "colors")?.extract()?,
            regions: required(dict, "regions")?.extract()?,
            offset: required(dict, "offset")?.extract()?,
        },
        _ => return Err(error("unknown built-in scalar normalization")),
    };
    Ok(NormSpec {
        kind,
        vmin: required(dict, "vmin")?.extract()?,
        vmax: required(dict, "vmax")?.extract()?,
        clip: required(dict, "clip")?.extract()?,
    })
}

/// CPU scalar-color owner. Queries materialize NumPy only on explicit request.
#[pyclass(module = "matplotlib_gx._native")]
pub(crate) struct ScalarMapping {
    source: Arc<Source>,
    colors: Arc<Vec<[f64; 4]>>,
    limits: (Option<f64>, Option<f64>),
    query: Option<Py<PyArray2<f64>>>,
}

#[pymethods]
impl ScalarMapping {
    #[staticmethod]
    fn validate_transform_bounds(low: f64, high: f64) -> PyResult<()> {
        if low.is_finite() && high.is_finite() {
            Ok(())
        } else {
            Err(color_error(ColorError::TransformBounds))
        }
    }

    #[staticmethod]
    #[pyo3(signature = (data, mask, alpha, masked_array, bytes=false, norm=true))]
    fn rgb(
        data: &Bound<'_, PyAny>,
        mask: &Bound<'_, PyAny>,
        alpha: PyReadonlyArrayDyn<'_, f64>,
        masked_array: bool,
        bytes: bool,
        norm: bool,
    ) -> PyResult<rgb::RgbMapping> {
        rgb::RgbMapping::create(data, mask, alpha, masked_array, bytes, norm)
    }
    #[staticmethod]
    fn prepare(data: &Bound<'_, PyAny>, mask: &Bound<'_, PyAny>) -> PyResult<ScalarSource> {
        Ok(ScalarSource {
            source: Arc::new(Source::read(data, mask)?),
        })
    }

    fn source_owner(&self) -> ScalarSource {
        ScalarSource {
            source: Arc::clone(&self.source),
        }
    }

    #[new]
    fn new(
        data: &Bound<'_, PyAny>,
        mask: &Bound<'_, PyAny>,
        config: &Bound<'_, PyDict>,
        lut: PyReadonlyArray2<'_, f64>,
        alpha: PyReadonlyArrayDyn<'_, f64>,
    ) -> PyResult<Self> {
        Self::build(
            Arc::new(Source::read(data, mask)?),
            config,
            lut,
            alpha.as_array().iter().copied().collect(),
        )
    }

    /// Reuse the resident scalar source for a new normalization/LUT declaration.
    fn restyle(
        &self,
        config: &Bound<'_, PyDict>,
        lut: PyReadonlyArray2<'_, f64>,
        alpha: PyReadonlyArrayDyn<'_, f64>,
    ) -> PyResult<Self> {
        Self::build(
            Arc::clone(&self.source),
            config,
            lut,
            alpha.as_array().iter().copied().collect(),
        )
    }

    fn limits(&self) -> (Option<f64>, Option<f64>) {
        self.limits
    }

    /// Stable compatibility ndarray identity for this mapping revision.
    fn query_rgba<'py>(&mut self, py: Python<'py>) -> PyResult<Bound<'py, PyArray2<f64>>> {
        if self.query.is_none() {
            if self.colors.is_empty() {
                self.query = Some(PyArray2::zeros(py, [0, 4], false).unbind());
            } else {
                let rows: Vec<Vec<f64>> = self.colors.iter().map(|row| row.to_vec()).collect();
                self.query = Some(PyArray2::from_vec2(py, &rows)?.unbind());
            }
        }
        Ok(self
            .query
            .as_ref()
            .ok_or_else(|| error("missing color query"))?
            .bind(py)
            .clone())
    }
}

impl ScalarMapping {
    fn build(
        source: Arc<Source>,
        config: &Bound<'_, PyDict>,
        lut: PyReadonlyArray2<'_, f64>,
        alpha: Vec<f64>,
    ) -> PyResult<Self> {
        let spec = norm(config)?;
        let resolved = spec.resolve(&source.samples).map_err(color_error)?;
        let lut_array = lut.as_array();
        if lut_array.ncols() != 4 {
            return Err(error("scalar LUT requires RGBA rows"));
        }
        let lut = ColorLut::new(
            lut_array
                .rows()
                .into_iter()
                .map(|row| [row[0], row[1], row[2], row[3]])
                .collect(),
        )
        .map_err(error)?;
        let values: Vec<Lookup> = if let Some(indices) = source
            .indices
            .as_ref()
            .filter(|_| matches!(spec.kind, NormKind::Identity))
        {
            indices
                .iter()
                .zip(&source.samples)
                .map(|(&value, sample)| Lookup::Index {
                    value,
                    masked: sample.masked,
                })
                .collect()
        } else {
            source
                .samples
                .iter()
                .map(|&value| resolved.map(value))
                .collect()
        };
        let colors = lut.map(&values, &alpha).map_err(error)?;
        Ok(Self {
            source,
            colors: Arc::new(colors),
            limits: resolved.limits,
            query: None,
        })
    }
}

/// Native scalar input transaction, separable from callbacks and color publication.
#[pyclass(module = "matplotlib_gx._native")]
pub(crate) struct ScalarSource {
    source: Arc<Source>,
}

#[pymethods]
impl ScalarSource {
    fn has_mask(&self) -> bool {
        self.source.samples.iter().any(|sample| sample.masked)
    }

    #[pyo3(signature = (low, high, inverse=false))]
    fn affine(&self, low: f64, high: f64, inverse: bool) -> PyResult<normalization::Normalized> {
        if !low.is_finite() || !high.is_finite() {
            return Err(color_error(ColorError::TransformBounds));
        }
        let precision = if inverse {
            Precision::F64
        } else {
            self.source.precision
        };
        let samples = self
            .source
            .samples
            .iter()
            .map(|sample| {
                let sample = Sample {
                    precision: if inverse {
                        Precision::F64
                    } else {
                        sample.precision
                    },
                    ..*sample
                };
                matplotlib_gx_core::color::affine_sample(sample, low, high, inverse, !inverse)
            })
            .collect();
        Ok(normalization::Normalized::samples(samples, precision))
    }
    #[pyo3(signature = (config, inverse=false))]
    fn transform(
        &self,
        config: &Bound<'_, PyDict>,
        inverse: bool,
    ) -> PyResult<normalization::Normalized> {
        let kind = norm(config)?.kind;
        let masked_input = config
            .get_item("masked_input")?
            .map(|v| v.extract::<bool>())
            .transpose()?
            .unwrap_or(true);
        let operation = |sample: Sample| kind.transformed(sample, inverse, masked_input);
        let mut precision = operation(Sample {
            value: 0.5,
            masked: false,
            precision: self.source.precision,
        })
        .map_err(color_error)?
        .precision;
        if self.source.samples.is_empty()
            && !masked_input
            && matches!(kind, NormKind::SymLog { .. })
        {
            precision = self.source.precision;
        }
        let linear_boundary = config
            .get_item("inverse_linear_boundary")?
            .map(|value| value.extract::<f64>())
            .transpose()?;
        let samples = kind
            .transformed_batch_with_boundary(
                &self.source.samples,
                inverse,
                masked_input,
                linear_boundary,
            )
            .map_err(color_error)?;
        Ok(normalization::Normalized::samples(samples, precision))
    }

    fn clipped(&self, low: f64, high: f64) -> normalization::Normalized {
        let samples = self
            .source
            .samples
            .iter()
            .map(|sample| {
                let value = if sample.value.is_nan() || low.is_nan() || high.is_nan() {
                    f64::NAN
                } else {
                    sample.value.max(low).min(high)
                };
                Sample {
                    value: sample.precision.round(value),
                    ..*sample
                }
            })
            .collect();
        normalization::Normalized::samples(samples, self.source.precision)
    }

    fn select_domain(
        &self,
        data: &Bound<'_, PyAny>,
        mask: &Bound<'_, PyAny>,
    ) -> PyResult<normalization::Normalized> {
        let domain = Source::read(data, mask)?;
        if domain.samples.len() != self.source.samples.len() {
            return Err(error("transform output size does not match source"));
        }
        let samples = self
            .source
            .samples
            .iter()
            .zip(domain.samples)
            .filter_map(|(&sample, transformed)| {
                (!transformed.masked && transformed.value.is_finite()).then_some(sample)
            })
            .collect();
        Ok(normalization::Normalized::samples(
            samples,
            self.source.precision,
        ))
    }
    fn lookup<'py>(
        &self,
        py: Python<'py>,
        lut: PyReadonlyArray2<'py, f64>,
        alpha: PyReadonlyArrayDyn<'py, f64>,
        bytes: bool,
    ) -> PyResult<(Bound<'py, PyAny>, Bound<'py, numpy::PyArray1<bool>>)> {
        normalization::lookup(py, &self.source, lut, alpha, bytes)
    }

    #[pyo3(signature = (config, inverse=false, scalar=false))]
    fn normalize(
        &self,
        config: &Bound<'_, PyDict>,
        inverse: bool,
        scalar: bool,
    ) -> PyResult<normalization::Normalized> {
        normalization::Normalized::create(&self.source, config, inverse, scalar)
    }
    fn centered_halfrange(&self, center: f64) -> PyResult<Option<f64>> {
        if self.source.samples.is_empty() {
            return Err(error(
                "zero-size array to reduction operation minimum which has no identity",
            ));
        }
        let any = self.source.samples.iter().any(|sample| !sample.masked);
        if !any {
            return Ok(None);
        }
        let spec = NormSpec {
            kind: NormKind::Centered { center },
            vmin: None,
            vmax: None,
            clip: false,
        };
        let (lo, hi) = spec.resolve_bounds(&self.source.samples);
        Ok(Some((hi.unwrap_or(center) - lo.unwrap_or(center)) / 2.))
    }
    fn resolve_limits(&self, config: &Bound<'_, PyDict>) -> PyResult<(Option<f64>, Option<f64>)> {
        Ok(norm(config)?.resolve_bounds(&self.source.samples))
    }

    fn map(
        &self,
        config: &Bound<'_, PyDict>,
        lut: PyReadonlyArray2<'_, f64>,
        alpha: PyReadonlyArrayDyn<'_, f64>,
    ) -> PyResult<ScalarMapping> {
        ScalarMapping::build(
            Arc::clone(&self.source),
            config,
            lut,
            alpha.as_array().iter().copied().collect(),
        )
    }
}
