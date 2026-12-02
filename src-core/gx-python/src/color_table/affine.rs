//! Mutable normalization arrays with one host notification per source operation.
use super::numeric;
use matplotlib_gx_core::{
    color::{
        affine,
        typed::{Buffer, Scalar, Storage},
    },
    numeric::{
        Precision,
        diagnostics::{BinaryOperation, OperationEvent},
    },
};
use pyo3::{exceptions::PyValueError, prelude::*};

type Event = (&'static str, u8, u8);
type ScalarResult<'py> = (Bound<'py, PyAny>, Event);
fn event(value: OperationEvent) -> Event {
    (
        value.operation,
        value.flags.bits(),
        value.ignored_flags.bits(),
    )
}
fn precision(storage: Storage) -> PyResult<Precision> {
    if let Storage::Float(p) = storage {
        Ok(p)
    } else {
        Err(PyValueError::new_err(
            "normalization requires floating storage",
        ))
    }
}
fn operand(value: &Bound<'_, PyAny>) -> PyResult<Buffer> {
    let value = numeric::read(value)?;
    if value.values.len() != 1 {
        return Err(PyValueError::new_err("normalization bound must be scalar"));
    }
    Ok(value)
}
#[pyclass(module = "matplotlib_gx._native")]
pub(crate) struct AffineArray {
    data: Py<PyAny>,
}
pub(super) fn prepare(value: &Bound<'_, PyAny>) -> PyResult<AffineArray> {
    precision(numeric::read(value)?.storage)?;
    Ok(AffineArray {
        data: value.clone().unbind(),
    })
}
#[pymethods]
impl AffineArray {
    fn fill_value<'py>(
        &self,
        py: Python<'py>,
        high: &Bound<'py, PyAny>,
    ) -> PyResult<ScalarResult<'py>> {
        let storage = numeric::read(self.data.bind(py))?.storage;
        let value = operand(high)?.values[0];
        let flags = storage.cast_flags(value);
        let converted = Buffer {
            storage,
            shape: vec![],
            values: vec![storage.cast(value)],
        };
        Ok((numeric::query(py, &converted)?, ("cast", flags.bits(), 0)))
    }
    fn filled<'py>(
        &self,
        py: Python<'py>,
        mask: &Bound<'py, PyAny>,
        high: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let mut values = numeric::read(self.data.bind(py))?;
        let mask = numeric::read(&numeric::broadcast(
            py,
            &numeric::array(py, mask)?,
            &values.shape,
        )?)?;
        if mask.values.iter().any(|v| v.integer() != 0) {
            let high = operand(high)?.values[0];
            let fill = values.storage.cast(high);
            for (value, mask) in values.values.iter_mut().zip(mask.values) {
                if mask.integer() != 0 {
                    *value = fill;
                }
            }
        }
        numeric::query(py, &values)
    }
    fn step(
        &self,
        py: Python<'_>,
        rhs: &Bound<'_, PyAny>,
        operation: &str,
    ) -> PyResult<(&'static str, u8, u8)> {
        let mut values = numeric::read(self.data.bind(py))?;
        let rhs = operand(rhs)?;
        let target = precision(values.storage)?;
        let working = precision(values.storage.promoted(rhs.storage))?;
        let operation = match operation {
            "subtract" => BinaryOperation::Subtract,
            "divide" => BinaryOperation::Divide,
            "multiply" => BinaryOperation::Multiply,
            "add" => BinaryOperation::Add,
            _ => return Err(PyValueError::new_err("unknown affine operation")),
        };
        let mut data = values.values.iter().map(|v| v.float()).collect::<Vec<_>>();
        let status =
            affine::array_assignment(&mut data, operation, working, target, rhs.values[0].float());
        values.values = data.into_iter().map(Scalar::Float).collect();
        numeric::write(py, self.data.bind(py), &values)?;
        Ok(event(status))
    }
    #[staticmethod]
    fn difference<'py>(
        py: Python<'py>,
        high: &Bound<'py, PyAny>,
        low: &Bound<'py, PyAny>,
    ) -> PyResult<ScalarResult<'py>> {
        let high = operand(high)?;
        let low = operand(low)?;
        let storage = high.storage.promoted(low.storage);
        let p = precision(storage)?;
        let result = affine::assignment(
            BinaryOperation::Subtract,
            p,
            p,
            high.values[0].float(),
            low.values[0].float(),
        );
        let buffer = Buffer {
            storage,
            shape: vec![],
            values: vec![Scalar::Float(result.value)],
        };
        Ok((
            numeric::query(py, &buffer)?,
            ("scalar subtract", result.flags.bits(), 0),
        ))
    }
}
