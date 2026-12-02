//! Masked multiplication followed by ufunc addition for affine inverse queries.
use super::numeric;
use matplotlib_gx_core::{
    color::{
        affine, masked,
        typed::{Buffer, Scalar, Storage},
    },
    numeric::diagnostics::{BinaryOperation, OperationEvent},
};
use pyo3::{exceptions::PyValueError, prelude::*};
type Event = (&'static str, u8, u8);
pub(super) type ScalarResult<'py> = (Bound<'py, PyAny>, Event);

fn scalar(value: &Bound<'_, PyAny>) -> PyResult<Buffer> {
    let values = numeric::read(value)?;
    if values.values.len() != 1 {
        return Err(PyValueError::new_err("affine inverse bound must be scalar"));
    }
    Ok(values)
}
fn compute(
    values: &mut Buffer,
    rhs: &Buffer,
    operation: BinaryOperation,
) -> PyResult<OperationEvent> {
    let storage = values.storage.promoted(rhs.storage);
    let Storage::Float(p) = storage else {
        return Err(PyValueError::new_err(
            "affine inverse requires a floating bound",
        ));
    };
    let mut data = values.values.iter().map(|v| v.float()).collect::<Vec<_>>();
    let event = affine::array_assignment(&mut data, operation, p, p, rhs.values[0].float());
    values.values = data.into_iter().map(Scalar::Float).collect();
    values.storage = storage;
    Ok(event)
}
#[pyclass(module = "matplotlib_gx._native")]
pub(crate) struct MaskedAffine {
    values: Buffer,
    mask: Vec<bool>,
    event: OperationEvent,
}
pub(super) fn multiply(data: &Bound<'_, PyAny>, rhs: &Bound<'_, PyAny>) -> PyResult<MaskedAffine> {
    let mut values = numeric::read(data)?;
    let event = compute(&mut values, &scalar(rhs)?, BinaryOperation::Multiply)?;
    Ok(MaskedAffine {
        mask: vec![false; values.values.len()],
        values,
        event,
    })
}
pub(super) fn difference<'py>(
    py: Python<'py>,
    high: &Bound<'py, PyAny>,
    low: &Bound<'py, PyAny>,
) -> PyResult<ScalarResult<'py>> {
    let mut high = scalar(high)?;
    let result = compute(&mut high, &scalar(low)?, BinaryOperation::Subtract)?;
    high.shape.clear();
    Ok((
        numeric::query(py, &high)?,
        ("scalar subtract", result.flags.bits(), 0),
    ))
}
#[pymethods]
impl MaskedAffine {
    fn event(&self) -> Event {
        (self.event.operation, self.event.flags.bits(), 0)
    }
    fn restore<'py>(
        &mut self,
        py: Python<'py>,
        source: &Bound<'py, PyAny>,
        mask: &Bound<'py, PyAny>,
    ) -> PyResult<()> {
        self.mask = numeric::read(&numeric::broadcast(
            py,
            &numeric::array(py, mask)?,
            &self.values.shape,
        )?)?
        .values
        .into_iter()
        .map(|v| v.integer() != 0)
        .collect();
        if self.values.shape.is_empty() && self.mask.first() == Some(&true) {
            // The masked scalar operation returns NumPy's canonical masked constant.
            self.values.values[0] = Scalar::Float(0.);
            Ok(())
        } else {
            masked::restore(&mut self.values, &numeric::read(source)?, &self.mask)
                .map_err(|e| numeric::error(py, e))
        }
    }
    fn add(&mut self, rhs: &Bound<'_, PyAny>) -> PyResult<Event> {
        let result = compute(&mut self.values, &scalar(rhs)?, BinaryOperation::Add)?;
        Ok((result.operation, result.flags.bits(), 0))
    }
    fn has_mask(&self) -> bool {
        self.mask.iter().any(|v| *v)
    }
    fn query<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        numeric::query(py, &self.values)
    }
    fn query_mask<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        numeric::query(
            py,
            &Buffer {
                storage: Storage::Bool,
                shape: self.values.shape.clone(),
                values: self
                    .mask
                    .iter()
                    .map(|v| Scalar::Integer(i128::from(*v)))
                    .collect(),
            },
        )
    }
}
