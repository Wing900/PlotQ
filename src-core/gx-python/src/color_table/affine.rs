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
fn weak_value<'py>(
    py: Python<'py>,
    value: &Bound<'py, PyAny>,
    storage: Storage,
) -> PyResult<ScalarResult<'py>> {
    let value = if value.is_instance_of::<pyo3::types::PyInt>()
        || value.is_instance_of::<pyo3::types::PyFloat>()
    {
        Scalar::Float(value.extract::<f64>()?)
    } else {
        operand(value)?.values[0]
    };
    let converted = affine::weak_operand(value.float(), precision(storage)?);
    let flags = converted.flags;
    let converted = Buffer {
        storage,
        shape: vec![],
        values: vec![Scalar::Float(converted.value)],
    };
    Ok((numeric::query(py, &converted)?, ("cast", flags.bits(), 0)))
}
#[pyclass(module = "matplotlib_gx._native")]
struct PowerSelection {
    values: Buffer,
}
#[pymethods]
impl PowerSelection {
    fn weak_operand<'py>(
        &self,
        py: Python<'py>,
        value: &Bound<'py, PyAny>,
    ) -> PyResult<ScalarResult<'py>> {
        weak_value(py, value, self.values.storage)
    }
    fn power(&mut self, gamma: &Bound<'_, PyAny>) -> PyResult<Event> {
        let gamma = operand(gamma)?;
        let storage = self.values.storage.promoted(gamma.storage);
        let p = precision(storage)?;
        let broadcast_exponent = gamma.shape.is_empty() || self.values.values.len() != 1;
        let mut flags = matplotlib_gx_core::numeric::diagnostics::ErrorFlags::NONE;
        for value in &mut self.values.values {
            let result = matplotlib_gx_core::color::power::evaluate_array(
                value.float(),
                gamma.values[0].float(),
                p,
                broadcast_exponent,
            );
            *value = Scalar::Float(result.value);
            flags = flags.union(result.flags);
        }
        self.values.storage = storage;
        Ok(("power", flags.bits(), 0))
    }
}
#[pymethods]
impl AffineArray {
    #[staticmethod]
    fn reciprocal<'py>(
        py: Python<'py>,
        gamma: &Bound<'py, PyAny>,
        mode: &str,
    ) -> PyResult<ScalarResult<'py>> {
        if mode == "python_int" {
            let bits = gamma.call_method0("bit_length")?.extract::<usize>()?;
            let kwargs = pyo3::types::PyDict::new(py);
            kwargs.set_item("signed", true)?;
            let bytes = gamma
                .call_method("to_bytes", (bits / 8 + 1, "little"), Some(&kwargs))?
                .extract::<Vec<u8>>()?;
            let value = matplotlib_gx_core::numeric::ratio::integer_reciprocal(&bytes).ok_or_else(
                || pyo3::exceptions::PyZeroDivisionError::new_err("division by zero"),
            )?;
            let buffer = Buffer {
                storage: Storage::Float(Precision::F64),
                shape: vec![],
                values: vec![Scalar::Float(value)],
            };
            return Ok((numeric::query(py, &buffer)?, ("divide", 0, 0)));
        }
        let gamma = if mode == "python_float" {
            Buffer {
                storage: Storage::Float(Precision::F64),
                shape: vec![],
                values: vec![Scalar::Float(gamma.extract::<f64>()?)],
            }
        } else {
            operand(gamma)?
        };
        let value = gamma.values[0].float();
        let python = mode.starts_with("python");
        if python && value == 0. {
            return Err(pyo3::exceptions::PyZeroDivisionError::new_err(
                if mode == "python_int" {
                    "division by zero"
                } else {
                    "float division by zero"
                },
            ));
        }
        let p = if python {
            Precision::F64
        } else {
            match gamma.storage {
                Storage::Float(p) => p,
                _ => Precision::F64,
            }
        };
        let result = affine::assignment(BinaryOperation::Divide, p, p, 1., value);
        let buffer = Buffer {
            storage: Storage::Float(p),
            shape: if mode == "array" { gamma.shape } else { vec![] },
            values: vec![Scalar::Float(result.value)],
        };
        Ok((
            numeric::query(py, &buffer)?,
            (
                if mode == "scalar" {
                    "scalar divide"
                } else {
                    "divide"
                },
                if python { 0 } else { result.flags.bits() },
                0,
            ),
        ))
    }
    fn weak_operand<'py>(
        &self,
        py: Python<'py>,
        value: &Bound<'py, PyAny>,
    ) -> PyResult<ScalarResult<'py>> {
        weak_value(py, value, numeric::read(self.data.bind(py))?.storage)
    }
    fn positive(&self, py: Python<'_>) -> PyResult<PowerSelection> {
        let mut values = numeric::read(self.data.bind(py))?;
        values.values.retain(|v| v.float() > 0.);
        values.shape = vec![values.values.len()];
        Ok(PowerSelection { values })
    }
    fn assign_positive(&self, py: Python<'_>, result: &PowerSelection) -> PyResult<Event> {
        let result = &result.values;
        let mut source = numeric::read(self.data.bind(py))?;
        let count = source.values.iter().filter(|v| v.float() > 0.).count();
        if result.values.len() != count && result.values.len() != 1 {
            return Err(PyValueError::new_err(format!(
                "NumPy boolean array indexing assignment cannot assign {} input values to the {} output values where the mask is true",
                result.values.len(),
                count
            )));
        }
        let mut flags = matplotlib_gx_core::numeric::diagnostics::ErrorFlags::NONE;
        let mut index = 0;
        for value in &mut source.values {
            if value.float() > 0. {
                let rhs = result.values[if result.values.len() == 1 { 0 } else { index }];
                flags = flags.union(source.storage.cast_flags(rhs));
                *value = source.storage.cast(rhs);
                index += 1;
            }
        }
        numeric::write(py, self.data.bind(py), &source)?;
        Ok(("cast", flags.bits(), 0))
    }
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
