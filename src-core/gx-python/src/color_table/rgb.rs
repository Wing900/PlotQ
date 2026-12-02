//! Standard image-color declarations with per-operation callback boundaries.
use super::numeric;
use matplotlib_gx_core::{
    color::{
        ColorError, Sample,
        rgb::{
            RgbEncoding,
            alpha::{self, AlphaError},
            stages::RgbStages,
        },
        typed::{Buffer, Scalar, Storage, TypedError},
    },
    numeric::{Precision, diagnostics::OperationEvent},
};
use pyo3::{
    exceptions::{PyOverflowError, PyValueError},
    prelude::*,
};
fn event(value: OperationEvent) -> (&'static str, u8, u8) {
    (
        value.operation,
        value.flags.bits(),
        value.ignored_flags.bits(),
    )
}
fn rgb_error(error: ColorError) -> PyErr {
    match error {
        ColorError::RgbRange => {
            PyValueError::new_err("Floating point image RGB values must be in the [0,1] range")
        }
        _ => PyValueError::new_err(error.to_string()),
    }
}
fn alpha_error(py: Python<'_>, error: AlphaError) -> PyErr {
    match error {
        AlphaError::Typed(e) => numeric::error(py, e),
        AlphaError::NaN => PyValueError::new_err("cannot convert float NaN to integer"),
        AlphaError::Infinite => {
            PyOverflowError::new_err("cannot convert float infinity to integer")
        }
        AlphaError::OutOfBounds(value) => {
            PyOverflowError::new_err(format!("Python integer {value} out of bounds for uint8"))
        }
        AlphaError::CLongOverflow => {
            PyOverflowError::new_err("Python int too large to convert to C long")
        }
    }
}
fn shape_text(shape: &[usize]) -> String {
    let content = shape
        .iter()
        .map(usize::to_string)
        .collect::<Vec<_>>()
        .join(",");
    format!("({content}{})", if shape.len() == 1 { "," } else { "" })
}
fn samples<'py>(
    py: Python<'py>,
    data: &Bound<'py, PyAny>,
    mask: &Bound<'py, PyAny>,
) -> PyResult<(Buffer, Vec<Sample>)> {
    let values = numeric::read(data)?;
    let precision = match values.storage {
        Storage::Unsigned(8) => Precision::F32,
        Storage::Float(p) => p,
        _ => {
            return Err(PyValueError::new_err(format!(
                "Image RGB array must be uint8 or floating point; found {}",
                values.storage.name()
            )));
        }
    };
    let mask = numeric::read(&numeric::broadcast(
        py,
        &numeric::array(py, mask)?,
        &values.shape,
    )?)?;
    let source = values
        .values
        .iter()
        .zip(mask.values)
        .map(|(value, mask)| Sample {
            value: value.float(),
            masked: mask.integer() != 0,
            precision,
        })
        .collect();
    Ok((values, source))
}

#[pyclass(module = "matplotlib_gx._native")]
pub(crate) struct RgbAlpha {
    values: Buffer,
    mode: String,
}
pub(super) fn alpha(value: &Bound<'_, PyAny>, mode: &str) -> PyResult<RgbAlpha> {
    let values = if mode == "python" {
        let scalar = if value.is_instance_of::<pyo3::types::PyInt>() {
            Scalar::Integer(
                value
                    .extract::<i128>()
                    .map_err(|_| alpha_error(value.py(), AlphaError::CLongOverflow))?,
            )
        } else {
            Scalar::Float(value.extract::<f64>()?)
        };
        Buffer {
            storage: if matches!(scalar, Scalar::Integer(_)) {
                Storage::Signed(64)
            } else {
                Storage::Float(Precision::F64)
            },
            values: vec![scalar],
            shape: vec![],
        }
    } else {
        numeric::read(value)?
    };
    Ok(RgbAlpha {
        values,
        mode: mode.to_owned(),
    })
}
#[pymethods]
impl RgbAlpha {
    fn multiply(&mut self, py: Python<'_>) -> PyResult<Option<(&'static str, u8, u8)>> {
        if self.mode == "python" {
            alpha::multiply_python(&mut self.values).map_err(|e| alpha_error(py, e))?;
            Ok(None)
        } else if self.mode == "masked" {
            alpha::multiply_masked(&mut self.values)
                .map(event)
                .map(Some)
                .map_err(|e| numeric::error(py, e))
        } else {
            alpha::multiply_numpy(&mut self.values, self.mode == "scalar")
                .map(event)
                .map(Some)
                .map_err(|e| numeric::error(py, e))
        }
    }
    fn restore<'py>(
        &mut self,
        py: Python<'py>,
        data: &Bound<'py, PyAny>,
        mask: &Bound<'py, PyAny>,
    ) -> PyResult<()> {
        let current = numeric::read(data)?;
        let mask = numeric::read(&numeric::broadcast(
            py,
            &numeric::array(py, mask)?,
            &current.shape,
        )?)?
        .values
        .into_iter()
        .map(|v| v.integer() != 0)
        .collect::<Vec<_>>();
        alpha::restore_masked(&mut self.values, &current, &mask).map_err(|e| numeric::error(py, e))
    }
    fn cast(&mut self, py: Python<'_>) -> PyResult<Option<(&'static str, u8, u8)>> {
        if matches!(self.mode.as_str(), "python" | "sequence") {
            alpha::cast_python(&mut self.values).map_err(|e| alpha_error(py, e))?;
            Ok(None)
        } else {
            Ok(Some(event(matplotlib_gx_core::color::array::cast(
                &mut self.values,
                Storage::Unsigned(8),
            ))))
        }
    }
}

#[pyclass(module = "matplotlib_gx._native")]
pub(crate) struct RgbPipeline {
    state: RgbStages,
    shape: Vec<usize>,
    encoding: RgbEncoding,
    masked_array: bool,
    nomask: bool,
    final_mask: Vec<bool>,
    dtype: Option<Py<PyAny>>,
}
pub(super) fn prepare<'py>(
    py: Python<'py>,
    data: &Bound<'py, PyAny>,
    mask: &Bound<'py, PyAny>,
    masked_array: bool,
    nomask: bool,
) -> PyResult<RgbPipeline> {
    let (values, samples) = samples(py, data, mask)?;
    if values.shape.len() != 3 || !matches!(values.shape[2], 3 | 4) {
        return Err(PyValueError::new_err("Third dimension must be 3 or 4"));
    }
    let encoding = match values.storage {
        Storage::Unsigned(8) => RgbEncoding::Bytes,
        Storage::Float(p) => RgbEncoding::Float(p),
        _ => unreachable!("sample declaration checked encoding"),
    };
    let state = RgbStages::new(
        &samples,
        values.shape[2],
        encoding,
        masked_array,
        values.shape[..2].to_vec(),
    )
    .map_err(rgb_error)?;
    let dtype = data.getattr("dtype")?;
    let nonnative = !dtype.getattr("isnative")?.extract::<bool>()?;
    Ok(RgbPipeline {
        state,
        shape: values.shape,
        encoding,
        masked_array,
        nomask,
        final_mask: vec![],
        dtype: if nonnative {
            Some(dtype.unbind())
        } else {
            None
        },
    })
}
impl RgbPipeline {
    fn assign(&mut self, py: Python<'_>, alpha: &Buffer) -> PyResult<(&'static str, u8, u8)> {
        self.state.assign_alpha(alpha).map(event).map_err(|e| {
            if e == TypedError::Shape {
                PyValueError::new_err(format!(
                    "could not broadcast input array from shape {} into shape {}",
                    shape_text(&alpha.shape),
                    shape_text(&self.shape[..2])
                ))
            } else {
                numeric::error(py, e)
            }
        })
    }
}
#[pymethods]
impl RgbPipeline {
    fn alpha(
        &mut self,
        py: Python<'_>,
        value: &Bound<'_, PyAny>,
    ) -> PyResult<(&'static str, u8, u8)> {
        self.assign(py, &numeric::read(value)?)
    }
    fn alpha_bytes(
        &mut self,
        py: Python<'_>,
        value: &RgbAlpha,
    ) -> PyResult<(&'static str, u8, u8)> {
        self.assign(py, &value.values)
    }
    fn clear_nan<'py>(
        &mut self,
        py: Python<'py>,
        data: &Bound<'py, PyAny>,
        mask: &Bound<'py, PyAny>,
    ) -> PyResult<()> {
        self.state
            .clear_nan(&samples(py, data, mask)?.1)
            .map_err(rgb_error)
    }
    fn validate(&self, norm: bool) -> PyResult<()> {
        if norm
            && matches!(self.encoding, RgbEncoding::Float(_))
            && self.state.colors.values.is_empty()
        {
            return Err(PyValueError::new_err(
                "zero-size array to reduction operation maximum which has no identity",
            ));
        }
        self.state.validate(norm).map_err(rgb_error)
    }
    fn multiply_bytes(&mut self) -> (&'static str, u8, u8) {
        event(self.state.multiply_bytes())
    }
    fn byte_input(&self) -> bool {
        matches!(self.encoding, RgbEncoding::Bytes)
    }
    fn restore_live(&self) -> bool {
        self.state.restore_live()
    }
    fn restore_multiply<'py>(
        &mut self,
        py: Python<'py>,
        data: &Bound<'py, PyAny>,
        mask: &Bound<'py, PyAny>,
        nomask: bool,
    ) -> PyResult<()> {
        if self.state.restore_live() {
            self.nomask = nomask;
            self.state
                .restore_multiply(Some(&samples(py, data, mask)?.1))
                .map_err(rgb_error)
        } else {
            self.state.restore_multiply(None).map_err(rgb_error)
        }
    }
    fn cast_bytes(&mut self) -> (&'static str, u8, u8) {
        event(self.state.cast_bytes())
    }
    fn normalize_bytes(&mut self) -> (&'static str, u8, u8) {
        // Masked division materializes its domain mask even with no masked input.
        if self.masked_array && self.shape[2] == 4 {
            self.nomask = false;
        }
        event(self.state.normalize_bytes())
    }
    fn final_mask<'py>(&mut self, py: Python<'py>, mask: &Bound<'py, PyAny>) -> PyResult<()> {
        self.final_mask = numeric::read(&numeric::broadcast(
            py,
            &numeric::array(py, mask)?,
            &self.shape,
        )?)?
        .values
        .into_iter()
        .map(|v| v.integer() != 0)
        .collect();
        self.state.source_masks(&self.final_mask).map_err(rgb_error)
    }
    fn shares_input(&self, bytes: bool) -> bool {
        self.state.shares_input(bytes)
    }
    fn nomask(&self) -> bool {
        self.nomask
    }
    fn apply_source_effects(
        &self,
        py: Python<'_>,
        value: &Bound<'_, PyAny>,
        bytes: bool,
    ) -> PyResult<()> {
        if !self.masked_array
            || !self.state.shares_input(bytes)
            || !self.final_mask.iter().any(|v| *v)
        {
            return Ok(());
        }
        let rows = Buffer {
            storage: Storage::Bool,
            shape: self.shape[..2].to_vec(),
            values: self
                .final_mask
                .as_chunks::<4>()
                .0
                .iter()
                .map(|row| Scalar::Integer(i128::from(row.iter().any(|v| *v))))
                .collect(),
        };
        value.set_item((numeric::query(py, &rows)?, 3), 0)
    }
    fn query<'py>(&self, py: Python<'py>, bytes: bool) -> PyResult<Bound<'py, PyAny>> {
        let storage = if bytes {
            Storage::Unsigned(8)
        } else {
            Storage::Float(self.state.colors.precision)
        };
        let values = Buffer {
            storage,
            shape: vec![self.shape[0], self.shape[1], 4],
            values: self
                .state
                .colors
                .values
                .iter()
                .flatten()
                .map(|v| {
                    if bytes {
                        Scalar::Integer(*v as i128)
                    } else {
                        Scalar::Float(*v)
                    }
                })
                .collect(),
        };
        let result = numeric::query(py, &values)?;
        if !bytes && let Some(dtype) = &self.dtype {
            result.call_method1("astype", (dtype.bind(py),))
        } else {
            Ok(result)
        }
    }
    fn query_mask<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        numeric::query(
            py,
            &Buffer {
                storage: Storage::Bool,
                shape: vec![self.shape[0], self.shape[1], 4],
                values: self
                    .state
                    .colors
                    .masks
                    .iter()
                    .flatten()
                    .map(|v| Scalar::Integer(i128::from(*v)))
                    .collect(),
            },
        )
    }
}
