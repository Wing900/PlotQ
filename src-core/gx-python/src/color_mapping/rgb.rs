use super::*;
use matplotlib_gx_core::color::rgb::{RgbColors, RgbEncoding, map_rgb_options};
use numpy::{
    PyArrayDyn, PyReadwriteArrayDyn, PyUntypedArray, PyUntypedArrayMethods, ndarray::IxDyn,
};

#[derive(Clone, Copy)]
struct RgbMode {
    masked_array: bool,
    bytes: bool,
    norm: bool,
}

#[pyclass(module = "matplotlib_gx._native")]
pub(crate) struct RgbMapping {
    source: Arc<Source>,
    channels: usize,
    width: usize,
    encoding: RgbEncoding,
    masked_array: bool,
    bytes: bool,
    norm: bool,
    colors: RgbColors,
    query: Option<Py<PyAny>>,
    mask_query: Option<Py<PyArray2<bool>>>,
}

impl RgbMapping {
    pub(super) fn create(
        data: &Bound<'_, PyAny>,
        mask: &Bound<'_, PyAny>,
        alpha: PyReadonlyArrayDyn<'_, f64>,
        masked_array: bool,
        bytes: bool,
        norm: bool,
    ) -> PyResult<Self> {
        let array = data.cast::<PyUntypedArray>()?;
        let shape = array.shape();
        if shape.len() != 3 || !matches!(shape[2], 3 | 4) {
            return Err(error("Third dimension must be 3 or 4"));
        }
        let encoding = if data.cast::<PyArrayDyn<u8>>().is_ok() {
            RgbEncoding::Bytes
        } else if data.cast::<PyArrayDyn<Float16>>().is_ok() {
            RgbEncoding::Float(Precision::F16)
        } else if data.cast::<PyArrayDyn<f32>>().is_ok() {
            RgbEncoding::Float(Precision::F32)
        } else if data.cast::<PyArrayDyn<f64>>().is_ok() {
            RgbEncoding::Float(Precision::F64)
        } else {
            return Err(error("Image RGB array must be uint8 or floating point"));
        };
        Self::build(
            Arc::new(Source::read(data, mask)?),
            shape[2],
            shape[1],
            encoding,
            RgbMode {
                masked_array,
                bytes,
                norm,
            },
            alpha.as_array().iter().copied().collect(),
        )
    }

    fn build(
        source: Arc<Source>,
        channels: usize,
        width: usize,
        encoding: RgbEncoding,
        mode: RgbMode,
        alpha: Vec<f64>,
    ) -> PyResult<Self> {
        let RgbMode {
            masked_array,
            bytes,
            norm,
        } = mode;
        let colors = map_rgb_options(
            &source.samples,
            channels,
            encoding,
            &alpha,
            masked_array,
            bytes,
            norm,
        )
        .map_err(color_error)?;
        Ok(Self {
            source,
            channels,
            width,
            encoding,
            masked_array,
            bytes,
            norm,
            colors,
            query: None,
            mask_query: None,
        })
    }
}

#[pymethods]
impl RgbMapping {
    fn shares_input(&self) -> bool {
        self.channels == 4
            && (matches!(self.encoding, RgbEncoding::Bytes) == self.bytes)
            && !self
                .source
                .samples
                .iter()
                .any(|s| !s.masked && s.value.is_nan())
    }

    fn restyle(&self, alpha: PyReadonlyArrayDyn<'_, f64>) -> PyResult<Self> {
        Self::build(
            Arc::clone(&self.source),
            self.channels,
            self.width,
            self.encoding,
            RgbMode {
                masked_array: self.masked_array,
                bytes: self.bytes,
                norm: self.norm,
            },
            alpha.as_array().iter().copied().collect(),
        )
    }

    fn query_rgba<'py>(&mut self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        if self.query.is_none() {
            macro_rules! array {
                ($type:ty, $convert:expr) => {{
                    let rows: Vec<Vec<$type>> = self
                        .colors
                        .values
                        .iter()
                        .map(|row| row.iter().map($convert).collect())
                        .collect();
                    if rows.is_empty() {
                        PyArray2::<$type>::zeros(py, [0, 4], false)
                            .into_any()
                            .unbind()
                    } else {
                        PyArray2::from_vec2(py, &rows)?.into_any().unbind()
                    }
                }};
            }
            self.query = Some(if self.bytes {
                array!(u8, |v| *v as u8)
            } else {
                match self.colors.precision {
                    Precision::F16 => array!(Float16, |v| Float16::from_f64(*v)),
                    Precision::F32 => array!(f32, |v| *v as f32),
                    Precision::F64 => array!(f64, |v| *v),
                }
            });
        }
        Ok(self
            .query
            .as_ref()
            .ok_or_else(|| error("missing RGB query"))?
            .bind(py)
            .clone())
    }

    fn query_mask<'py>(&mut self, py: Python<'py>) -> PyResult<Bound<'py, PyArray2<bool>>> {
        if self.mask_query.is_none() {
            let rows: Vec<Vec<bool>> = self.colors.masks.iter().map(|row| row.to_vec()).collect();
            self.mask_query = Some(if rows.is_empty() {
                PyArray2::zeros(py, [0, 4], false).unbind()
            } else {
                PyArray2::from_vec2(py, &rows)?.unbind()
            });
        }
        Ok(self
            .mask_query
            .as_ref()
            .ok_or_else(|| error("missing RGB mask query"))?
            .bind(py)
            .clone())
    }

    // Standard Colorizer mutates masked RGBA input alpha unless NaN handling
    // first copies the input. Preserve that observable source-query behavior.
    fn apply_source_effects(
        &self,
        data: &Bound<'_, PyAny>,
        mask: &Bound<'_, PyAny>,
    ) -> PyResult<()> {
        if self.channels != 4
            || !self.masked_array
            || !self.shares_input()
            || !self.source.samples.iter().any(|s| s.masked)
        {
            return Ok(());
        }
        let affected: Vec<usize> = self
            .source
            .samples
            .as_chunks::<4>()
            .0
            .iter()
            .enumerate()
            .filter_map(|(i, pixel)| pixel.iter().any(|v| v.masked).then_some(i))
            .collect();
        macro_rules! write {
            ($type:ty, $zero:expr) => {
                if let Ok(mut raw) = data.extract::<PyReadwriteArrayDyn<'_, $type>>() {
                    let mut raw = raw.as_array_mut();
                    for &i in &affected {
                        raw[IxDyn(&[i / self.width, i % self.width, 3])] = $zero;
                    }
                    true
                } else {
                    false
                }
            };
        }
        let written =
            write!(u8, 0) || write!(Float16, Float16::ZERO) || write!(f32, 0.) || write!(f64, 0.);
        if !written {
            return Err(error("RGBA input storage is not writable"));
        }
        if let Ok(mut mask) = mask.extract::<PyReadwriteArrayDyn<'_, bool>>() {
            let mut mask = mask.as_array_mut();
            for &i in &affected {
                mask[IxDyn(&[i / self.width, i % self.width, 3])] = false;
            }
        }
        Ok(())
    }
}
