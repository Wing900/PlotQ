//! Operation boundaries for live masked coordinates and bivariate table declarations.
use super::{bivariate, lookup::ColorValues, numeric};
use matplotlib_gx_core::{
    color::{
        array,
        bivariate::{coordinates::Coordinate, indexing},
        typed::{Buffer, Scalar, Storage},
    },
    numeric::diagnostics::{ErrorFlags, OperationEvent},
};
use pyo3::prelude::*;

type Event = (&'static str, u8, u8);
fn event(value: OperationEvent) -> Event {
    (
        value.operation,
        value.flags.bits(),
        value.ignored_flags.bits(),
    )
}

struct PreparedScale {
    value: Coordinate,
    bins: usize,
    flags: ErrorFlags,
}

#[pyclass(module = "matplotlib_gx._native")]
pub(crate) struct BivariateAxis {
    source: Py<PyAny>,
    prepared: Option<PreparedScale>,
}
pub(super) fn axis(value: &Bound<'_, PyAny>) -> BivariateAxis {
    BivariateAxis {
        source: value.clone().unbind(),
        prepared: None,
    }
}
#[pymethods]
impl BivariateAxis {
    fn prepare(&mut self, py: Python<'_>, bins: usize, separate_cast: bool) -> PyResult<Event> {
        use crate::numeric_array::{self, Scalar as RawScalar};
        use matplotlib_gx_core::numeric::{diagnostics::ErrorFlags, float_storage};
        let source = self.source.bind(py);
        let data = source.getattr("data")?;
        let mut value = bivariate::coordinate(py, &data, &source.getattr("mask")?)?;
        let mut flags = ErrorFlags::NONE;
        let mut working = Vec::with_capacity(value.data.values.len());
        numeric_array::visit(&data, |entry| {
            let widened = match entry {
                RawScalar::Single(v) => {
                    let result = float_storage::cast_single(v);
                    flags = flags.union(result.flags);
                    result.value
                }
                _ => entry.arithmetic_float(),
            };
            working.push(Scalar::Float(widened));
            Ok(())
        })?;
        value.data.values = working;
        self.prepared = Some(PreparedScale {
            value,
            bins,
            flags: if separate_cast {
                ErrorFlags::NONE
            } else {
                flags
            },
        });
        Ok(("cast", if separate_cast { flags.bits() } else { 0 }, 0))
    }
    fn scale(&mut self, py: Python<'_>) -> PyResult<Event> {
        let source = self.source.bind(py);
        let data = source.getattr("data")?;
        let mut prepared = self.prepared.take().ok_or_else(|| {
            pyo3::exceptions::PyValueError::new_err("coordinate scaling requires preparation")
        })?;
        let mut outcome = indexing::scale(&mut prepared.value, prepared.bins)
            .map_err(|e| numeric::error(py, e))?;
        outcome.flags = outcome.flags.union(prepared.flags);
        numeric::write(py, &data, &prepared.value.data)?;
        Ok(event(outcome))
    }

    fn upper(&self, py: Python<'_>, bins: usize) -> PyResult<Event> {
        let source = self.source.bind(py);
        let data = source.getattr("data")?;
        let mut value = bivariate::coordinate(py, &data, &source.getattr("mask")?)?;
        let outcome = indexing::upper(&mut value, bins).map_err(|e| numeric::error(py, e))?;
        numeric::write(py, &data, &value.data)?;
        Ok(event(outcome))
    }
}

#[pyclass(module = "matplotlib_gx._native")]
pub(crate) struct BivariateIndices {
    values: indexing::Selection,
}
pub(super) fn indices(
    py: Python<'_>,
    first: &Bound<'_, PyAny>,
    second: &Bound<'_, PyAny>,
    bins: [usize; 2],
) -> PyResult<BivariateIndices> {
    let first = bivariate::coordinate(py, &first.getattr("data")?, &first.getattr("mask")?)?;
    let second = bivariate::coordinate(py, &second.getattr("data")?, &second.getattr("mask")?)?;
    bivariate::compatible(py, &first, &second)?;
    Ok(BivariateIndices {
        values: indexing::select(&first, &second, bins).map_err(|e| numeric::error(py, e))?,
    })
}
#[pymethods]
impl BivariateIndices {
    fn take(&self, py: Python<'_>, lut: &Bound<'_, PyAny>) -> PyResult<BivariateColors> {
        let dtype = lut.getattr("dtype")?;
        let nonnative = !dtype.getattr("isnative")?.extract::<bool>()?;
        Ok(BivariateColors {
            values: self
                .values
                .take(&numeric::read_preserving_nan(lut)?)
                .map_err(|e| bivariate::error(py, e))?,
            bad: self.values.bad.clone(),
            outside: self.values.outside.clone(),
            dtype: if nonnative {
                Some(dtype.unbind())
            } else {
                None
            },
        })
    }
}

#[pyclass(module = "matplotlib_gx._native")]
pub(crate) struct BivariateColors {
    values: Buffer,
    bad: Vec<bool>,
    outside: Vec<bool>,
    dtype: Option<Py<PyAny>>,
}
#[pymethods]
impl BivariateColors {
    fn assign(&mut self, py: Python<'_>, rgba: &Bound<'_, PyAny>, bad: bool) -> PyResult<Event> {
        let rgba = numeric::read_preserving_nan(&numeric::array(py, rgba)?)?;
        array::assign_rows(
            &mut self.values,
            if bad { &self.bad } else { &self.outside },
            &rgba,
        )
        .map(event)
        .map_err(|e| numeric::error(py, e))
    }
    fn multiply_bytes(&mut self, py: Python<'_>) -> PyResult<Event> {
        // NumPy's non-inplace multiply materializes native byte order.
        self.dtype = None;
        array::multiply_bytes(&mut self.values)
            .map(event)
            .map_err(|e| numeric::error(py, e))
    }
    fn cast_bytes(&mut self) -> Event {
        self.dtype = None;
        event(array::cast(&mut self.values, Storage::Unsigned(8)))
    }
    fn alpha(&mut self, py: Python<'_>, alpha: &ColorValues) -> PyResult<Event> {
        array::assign_alpha(&mut self.values, alpha.data())
            .map(event)
            .map_err(|e| numeric::error(py, e))
    }
    fn clear_bad(&mut self, py: Python<'_>, rgba: &Bound<'_, PyAny>) -> PyResult<()> {
        let rgba = numeric::read(&numeric::array(py, rgba)?)?;
        if rgba.values.iter().all(|v| v.float() == 0.) {
            array::clear_bad(&mut self.values, &self.bad).map_err(|e| numeric::error(py, e))?;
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
