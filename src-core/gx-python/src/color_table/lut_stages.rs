//! Resident typed LUT arrays with explicit source arithmetic and callback boundaries.
use super::{affine, difference, numeric};
use matplotlib_gx_core::{
    color::{
        array::{
            operations,
            values::{self, Array, Evaluated},
        },
        table::{stages, value_stages},
        typed::{Buffer, Storage, TypedError},
    },
    numeric::{
        Precision,
        diagnostics::{BinaryOperation, OperationEvent},
    },
};
use pyo3::{
    exceptions::{PyIndexError, PyRuntimeError, PyTypeError, PyValueError},
    prelude::*,
};
#[path = "lut_components.rs"]
mod components;
// Only captured native data may be accessed inside this boundary. Host callbacks,
// declaration reads and diagnostic publication stay outside the scoped closure.
fn kernel<T>(apply: impl FnOnce() -> T) -> PyResult<T> {
    matplotlib_gx_core::numeric::scoped_kernel(apply)
        .map(|(value, _status)| value)
        .map_err(|error| PyRuntimeError::new_err(error.to_string()))
}
type Event = (&'static str, u8, u8);
type ScalarResult<'py> = (Bound<'py, PyAny>, Event);
fn event(value: OperationEvent) -> Event {
    (
        value.operation,
        value.flags.bits(),
        value.ignored_flags.bits(),
    )
}
fn error(py: Python<'_>, value: stages::Error) -> PyErr {
    match value {
        stages::Error::Typed(e) => numeric::error(py, e),
        stages::Error::Endpoints => {
            PyValueError::new_err("data mapping points must start with x=0 and end with x=1")
        }
        stages::Error::Index { index, size } => PyIndexError::new_err(format!(
            "index {index} is out of bounds for axis 0 with size {size}"
        )),
    }
}
fn arithmetic_error(py: Python<'_>, value: values::Error) -> PyErr {
    match value {
        values::Error::Typed(e) => numeric::error(py, e),
        values::Error::Runtime(e) => PyRuntimeError::new_err(e.to_string()),
    }
}
fn source_error(py: Python<'_>, value: value_stages::Error) -> PyErr {
    match value {
        value_stages::Error::Source(e) => error(py, e),
        value_stages::Error::Arithmetic(e) => arithmetic_error(py, e),
    }
}
#[pyclass(module = "matplotlib_gx._native")]
pub(crate) struct LutArray {
    pub(super) values: Array,
    event: Event,
}
impl From<Evaluated> for LutArray {
    fn from(value: Evaluated) -> Self {
        Self {
            values: value.values,
            event: event(value.event),
        }
    }
}
impl LutArray {
    fn owned(values: impl Into<Array>) -> Self {
        Self {
            values: values.into(),
            event: ("cast", 0, 0),
        }
    }
    fn validate_broadcast(&self, rhs: &Self) -> PyResult<()> {
        let left = &self.values.real().shape;
        let right = &rhs.values.real().shape;
        if matplotlib_gx_core::numeric::broadcast::shape(left, right).is_some() {
            return Ok(());
        }
        let shape = |shape: &[usize]| {
            format!(
                "({}{})",
                shape
                    .iter()
                    .map(usize::to_string)
                    .collect::<Vec<_>>()
                    .join(","),
                if shape.len() == 1 { "," } else { "" }
            )
        };
        Err(PyValueError::new_err(format!(
            "operands could not be broadcast together with shapes {} {} ",
            shape(left),
            shape(right)
        )))
    }
}
pub(super) fn values(value: &Bound<'_, PyAny>) -> PyResult<LutArray> {
    Ok(LutArray::owned(components::read(value)?))
}
pub(super) fn positions(py: Python<'_>, count: usize) -> PyResult<LutArray> {
    Ok(LutArray::owned(
        kernel(|| stages::positions(count))?.map_err(|e| numeric::error(py, e))?,
    ))
}
#[pymethods]
impl LutArray {
    fn event(&self) -> Event {
        self.event
    }
    fn prepare_operand(
        &self,
        rhs: &Self,
        operation: &str,
        buffer_size: usize,
    ) -> PyResult<(i8, Option<Self>)> {
        let op = if operation == "divide" {
            BinaryOperation::Divide
        } else {
            BinaryOperation::Multiply
        };
        let source = self.values.real();
        let storage = operations::output_storage(source.storage, rhs.values.real().storage, op);
        if storage == source.storage {
            return Ok((0, None));
        }
        if source.shape.len() > 1 || (source.shape.len() == 1 && source.values.len() > buffer_size)
        {
            return Ok((-1, None));
        }
        Ok((
            1,
            Some(Self::from(kernel(|| self.values.promoted(storage))?)),
        ))
    }
    fn column(&self, py: Python<'_>, index: usize) -> PyResult<Self> {
        self.values
            .column(index)
            .map(Self::owned)
            .map_err(|e| numeric::error(py, e))
    }
    fn endpoints(&self, py: Python<'_>) -> PyResult<()> {
        kernel(|| value_stages::endpoints(&self.values))?.map_err(|e| source_error(py, e))
    }
    fn differences(&self, py: Python<'_>) -> PyResult<Self> {
        kernel(|| value_stages::differences(&self.values))?
            .map(Self::from)
            .map_err(|e| source_error(py, e))
    }
    fn decreasing(&self) -> PyResult<(bool, Event)> {
        let (value, status) = kernel(|| self.values.decreasing())?;
        Ok((value, event(status)))
    }
    fn interior(&self, py: Python<'_>) -> PyResult<Self> {
        let length = self.values.real().shape.first().copied().unwrap_or(0);
        self.values
            .slice(1.min(length), length.saturating_sub(1).max(1.min(length)))
            .map(Self::owned)
            .map_err(|e| numeric::error(py, e))
    }
    fn endpoint(&self, py: Python<'_>, last: bool, scalar: bool) -> PyResult<Self> {
        let size = self.values.real().values.len();
        if size == 0 {
            return Err(error(
                py,
                stages::Error::Index {
                    index: if last { -1 } else { 0 },
                    size,
                },
            ));
        }
        self.values
            .gather(
                &[if last { size - 1 } else { 0 }],
                if scalar { vec![] } else { vec![1] },
            )
            .map(Self::owned)
            .map_err(|e| numeric::error(py, e))
    }
    fn weak_operand<'py>(
        &self,
        py: Python<'py>,
        value: &Bound<'py, PyAny>,
    ) -> PyResult<ScalarResult<'py>> {
        let storage = self.values.real().storage;
        if matches!(storage, Storage::Float(_)) {
            affine::weak_value(py, value, storage)
        } else {
            let storage = if storage == Storage::Bool
                && value.get_type().is(py.get_type::<pyo3::types::PyInt>())
            {
                Storage::Signed(64)
            } else {
                storage
            };
            Ok((
                numeric::query_preserving_nan(py, &difference::weak(value, storage)?)?,
                ("cast", 0, 0),
            ))
        }
    }
    fn binary(&self, py: Python<'_>, rhs: &Self, operation: &str) -> PyResult<Self> {
        let operation = match operation {
            "subtract" => BinaryOperation::Subtract,
            "add" => BinaryOperation::Add,
            "multiply" => BinaryOperation::Multiply,
            "divide" => BinaryOperation::Divide,
            _ => return Err(PyValueError::new_err("unknown LUT operation")),
        };
        if matches!(operation, BinaryOperation::Subtract)
            && self.values.real().storage == Storage::Bool
            && rhs.values.real().storage == Storage::Bool
        {
            return Err(PyTypeError::new_err(
                "numpy boolean subtract, the `-` operator, is not supported, use the bitwise_xor, the `^` operator, or the logical_xor function instead.",
            ));
        }
        self.validate_broadcast(rhs)?;
        kernel(|| values::binary(&self.values, &rhs.values, operation))?
            .map(Self::from)
            .map_err(|e| arithmetic_error(py, e))
    }
    fn power(&self, py: Python<'_>, rhs: &Self) -> PyResult<Self> {
        self.validate_broadcast(rhs)?;
        kernel(|| values::power(&self.values, &rhs.values))?
            .map(Self::from)
            .map_err(|e| arithmetic_error(py, e))
    }

    #[pyo3(signature=(warn=true))]
    fn cast_double(&mut self, py: Python<'_>, warn: bool) -> PyResult<Event> {
        if warn && self.values.is_complex() {
            let category = py.import("numpy.exceptions")?.getattr("ComplexWarning")?;
            py.import("warnings")?.call_method1(
                "warn",
                (
                    "Casting complex values to real discards the imaginary part",
                    category,
                ),
            )?;
        }
        Ok(event(kernel(|| self.values.cast_double())?))
    }
    fn promote_double(&mut self) -> PyResult<Event> {
        let result = kernel(|| self.values.promoted(Storage::Float(Precision::F64)))?;
        self.values = result.values;
        Ok(event(result.event))
    }
    fn clip(&mut self) -> PyResult<()> {
        kernel(|| self.values.clip())
    }
    fn search(&self, py: Python<'_>, queries: &Self) -> PyResult<LutIndices> {
        let indices = kernel(|| value_stages::searchsorted(&self.values, &queries.values))?
            .map_err(|e| source_error(py, e))?;
        let mut shape = queries.values.real().shape.clone();
        let rows = shape
            .first()
            .copied()
            .ok_or_else(|| numeric::error(py, TypedError::Shape))?;
        let width = shape[1..]
            .iter()
            .try_fold(1_usize, |a, b| a.checked_mul(*b))
            .ok_or_else(|| numeric::error(py, TypedError::Capacity))?;
        let start = 1.min(rows);
        let end = rows.saturating_sub(1).max(start);
        shape[0] = end - start;
        Ok(LutIndices {
            values: indices[start * width..end * width].to_vec(),
            shape,
        })
    }

    fn concatenate(&self, py: Python<'_>, middle: &Self, last: &Self) -> PyResult<Self> {
        components::concatenate(py, [&self.values, &middle.values, &last.values]).map(Self::owned)
    }
    fn query<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        components::query(py, &self.values)
    }
}
#[pyclass(module = "matplotlib_gx._native")]
pub(crate) struct LutIndices {
    values: Vec<usize>,
    shape: Vec<usize>,
}
#[pymethods]
impl LutIndices {
    fn take(&self, py: Python<'_>, array: &LutArray, previous: bool) -> PyResult<LutArray> {
        value_stages::take(&array.values, &self.values, if previous { -1 } else { 0 })
            .map_err(|e| source_error(py, e))
            .and_then(|mut values| {
                values
                    .reshape(self.shape.clone())
                    .map_err(|e| numeric::error(py, e))?;
                Ok(LutArray::owned(values))
            })
    }
}
