//! Operation-sized LUT declarations; callbacks run only between released native borrows.
use super::numeric;
use matplotlib_gx_core::{
    color::{
        array,
        indexing::{Coordinates, Indices},
        typed::{Buffer, Scalar, Storage},
    },
    numeric::diagnostics::OperationEvent,
};
use pyo3::prelude::*;
fn event(value: OperationEvent) -> (&'static str, u8, u8) {
    (
        value.operation,
        value.flags.bits(),
        value.ignored_flags.bits(),
    )
}

#[pyclass(module = "matplotlib_gx._native")]
pub(crate) struct LookupCoordinates {
    values: Coordinates,
}
pub(super) fn coordinates(value: &Bound<'_, PyAny>) -> PyResult<LookupCoordinates> {
    Ok(LookupCoordinates {
        values: Coordinates::new(numeric::read(value)?),
    })
}
#[pymethods]
impl LookupCoordinates {
    fn floating(&self) -> bool {
        self.values.floating()
    }
    fn factor(&mut self, count: i128) -> (&'static str, u8, u8) {
        event(self.values.factor(count))
    }
    fn multiply(&mut self, py: Python<'_>) -> PyResult<(&'static str, u8, u8)> {
        self.values
            .multiply()
            .map(event)
            .map_err(|e| numeric::error(py, e))
    }
    fn upper_compare(&mut self, py: Python<'_>, count: i128) -> PyResult<(&'static str, u8, u8)> {
        self.values
            .upper_compare(count)
            .map(event)
            .map_err(|e| numeric::error(py, e))
    }
    fn upper_assign(&mut self, py: Python<'_>) -> PyResult<(&'static str, u8, u8)> {
        self.values
            .upper_assign()
            .map(event)
            .map_err(|e| numeric::error(py, e))
    }
    fn over(&mut self, count: i128) -> (&'static str, u8, u8) {
        event(self.values.over(count))
    }
    fn finish<'py>(
        &self,
        py: Python<'py>,
        mask: &Bound<'py, PyAny>,
        sentinels: [i128; 3],
    ) -> PyResult<LookupIndices> {
        let mask = numeric::read(&numeric::broadcast(
            py,
            &numeric::array(py, mask)?,
            self.values.shape(),
        )?)?
        .values
        .into_iter()
        .map(|v| v.integer() != 0)
        .collect::<Vec<_>>();
        let explicit = mask.iter().any(|v| *v);
        Ok(LookupIndices {
            values: self
                .values
                .finish(&mask, sentinels)
                .map_err(|e| numeric::error(py, e))?,
            explicit,
        })
    }
}
#[pyclass(module = "matplotlib_gx._native")]
pub(crate) struct LookupIndices {
    values: Indices,
    explicit: bool,
}
#[pymethods]
impl LookupIndices {
    fn has_mask(&self) -> bool {
        self.explicit
    }
    fn bad<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        numeric::query(
            py,
            &Buffer {
                storage: Storage::Bool,
                shape: self.values.shape.clone(),
                values: self
                    .values
                    .bad
                    .iter()
                    .map(|v| Scalar::Integer(i128::from(*v)))
                    .collect(),
            },
        )
    }
    fn take(&self, py: Python<'_>, table: &ColorValues) -> PyResult<LookupColors> {
        Ok(LookupColors {
            values: array::take(&table.values, &self.values).map_err(|e| numeric::error(py, e))?,
            dtype: table.dtype.as_ref().map(|dtype| dtype.clone_ref(py)),
        })
    }
}
#[pyclass(module = "matplotlib_gx._native")]
pub(crate) struct ColorValues {
    values: Buffer,
    dtype: Option<Py<PyAny>>,
}
impl ColorValues {
    pub(super) fn data(&self) -> &Buffer {
        &self.values
    }
}
pub(super) fn values(value: &Bound<'_, PyAny>) -> PyResult<ColorValues> {
    let dtype = value.getattr("dtype")?;
    let nonnative = !dtype.getattr("isnative")?.extract::<bool>()?;
    Ok(ColorValues {
        values: numeric::read(value)?,
        dtype: if nonnative {
            Some(dtype.unbind())
        } else {
            None
        },
    })
}
#[pymethods]
impl ColorValues {
    fn clip(&mut self) {
        array::clip(&mut self.values);
    }
    fn multiply_bytes(&mut self, py: Python<'_>) -> PyResult<(&'static str, u8, u8)> {
        array::multiply_bytes(&mut self.values)
            .map(event)
            .map_err(|e| numeric::error(py, e))
    }
    fn cast_bytes(&mut self) -> (&'static str, u8, u8) {
        self.dtype = None;
        event(array::cast(&mut self.values, Storage::Unsigned(8)))
    }
    fn multiply_masked_bytes(
        &mut self,
        py: Python<'_>,
        mask: &Bound<'_, PyAny>,
    ) -> PyResult<(&'static str, u8, u8)> {
        let mask = numeric::read(&numeric::broadcast(
            py,
            &numeric::array(py, mask)?,
            &self.values.shape,
        )?)?
        .values
        .into_iter()
        .map(|v| v.integer() != 0)
        .collect::<Vec<_>>();
        array::multiply_masked_bytes(&mut self.values, &mask)
            .map(event)
            .map_err(|e| numeric::error(py, e))
    }
}
#[pyclass(module = "matplotlib_gx._native")]
pub(crate) struct LookupColors {
    values: Buffer,
    dtype: Option<Py<PyAny>>,
}
#[pymethods]
impl LookupColors {
    fn alpha(&mut self, py: Python<'_>, alpha: &ColorValues) -> PyResult<(&'static str, u8, u8)> {
        array::assign_alpha(&mut self.values, &alpha.values)
            .map(event)
            .map_err(|e| numeric::error(py, e))
    }
    fn clear_bad(
        &mut self,
        py: Python<'_>,
        table: &ColorValues,
        mask: &Bound<'_, PyAny>,
    ) -> PyResult<()> {
        if table.values.values.is_empty() {
            return Err(pyo3::exceptions::PyIndexError::new_err(
                "index -1 is out of bounds for axis 0 with size 0",
            ));
        }
        if table
            .values
            .values
            .iter()
            .rev()
            .take(4)
            .all(|v| v.float() == 0.)
        {
            let bad = numeric::read(&numeric::array(py, mask)?)?
                .values
                .into_iter()
                .map(|v| v.integer() != 0)
                .collect::<Vec<_>>();
            array::clear_bad(&mut self.values, &bad).map_err(|e| numeric::error(py, e))?;
        }
        Ok(())
    }
    fn clear_bad_live(
        &mut self,
        py: Python<'_>,
        table: &Bound<'_, PyAny>,
        mask: &Bound<'_, PyAny>,
    ) -> PyResult<()> {
        let last = numeric::read(&table.get_item(-1)?)?;
        if last.values.iter().all(|v| v.float() == 0.) {
            let bad = numeric::read(&numeric::array(py, mask)?)?
                .values
                .into_iter()
                .map(|v| v.integer() != 0)
                .collect::<Vec<_>>();
            array::clear_bad(&mut self.values, &bad).map_err(|e| numeric::error(py, e))?;
        }
        Ok(())
    }
    fn query<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        let result = numeric::query(py, &self.values)?;
        if let Some(dtype) = &self.dtype {
            result.call_method1("astype", (dtype.bind(py),))
        } else {
            Ok(result)
        }
    }
}
