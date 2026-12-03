//! Resident declarations for the explicit NumPy object-loop Python number protocol.
//!
//! This owner stores object references without coercion. Numeric ndarray inputs keep
//! their independent typed owner; conversion into an object loop occurs only when
//! that source operation resolves an object dtype.
use matplotlib_gx_core::numeric::broadcast;
use numpy::{
    IntoPyArray,
    ndarray::{ArrayD, IxDyn},
};
use pyo3::{
    exceptions::{PyIndexError, PyValueError},
    prelude::*,
};

pub(crate) struct Array {
    pub(crate) shape: Vec<usize>,
    pub(crate) values: Vec<Py<PyAny>>,
}
impl Array {
    pub(crate) fn read(source: &Bound<'_, PyAny>) -> PyResult<Self> {
        let shape = source.getattr("shape")?.extract::<Vec<usize>>()?;
        let values = source
            .getattr("flat")?
            .try_iter()?
            .map(|v| v.map(Bound::unbind))
            .collect::<PyResult<Vec<_>>>()?;
        Ok(Self { shape, values })
    }
    pub(crate) fn gather(
        &self,
        py: Python<'_>,
        indices: &[usize],
        shape: Vec<usize>,
    ) -> PyResult<Self> {
        if shape.iter().try_fold(1_usize, |a, b| a.checked_mul(*b)) != Some(indices.len()) {
            return Err(PyValueError::new_err("object declaration shape mismatch"));
        }
        let values = indices
            .iter()
            .map(|&index| {
                self.values
                    .get(index)
                    .map(|v| v.clone_ref(py))
                    .ok_or_else(|| PyIndexError::new_err("object declaration index out of bounds"))
            })
            .collect::<PyResult<Vec<_>>>()?;
        Ok(Self { shape, values })
    }
    pub(crate) fn query<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        let objects = self.values.iter().map(|v| v.clone_ref(py)).collect();
        Ok(ArrayD::from_shape_vec(IxDyn(&self.shape), objects)
            .map_err(|e| PyValueError::new_err(e.to_string()))?
            .into_pyarray(py)
            .into_any())
    }
    pub(crate) fn column(&self, py: Python<'_>, column: usize) -> PyResult<Self> {
        if self.shape.len() != 2 || column >= self.shape[1] {
            return Err(PyIndexError::new_err("object column outside declaration"));
        }
        self.gather(
            py,
            &(0..self.shape[0])
                .map(|row| row * self.shape[1] + column)
                .collect::<Vec<_>>(),
            vec![self.shape[0]],
        )
    }
    pub(crate) fn slice(&self, py: Python<'_>, start: usize, end: usize) -> PyResult<Self> {
        let Some(&rows) = self.shape.first() else {
            return Err(PyIndexError::new_err("object scalar cannot be sliced"));
        };
        if start > end || end > rows {
            return Err(PyIndexError::new_err("object slice outside declaration"));
        }
        let width = self.shape[1..]
            .iter()
            .try_fold(1_usize, |a, b| a.checked_mul(*b))
            .ok_or_else(|| PyValueError::new_err("object shape overflow"))?;
        let mut shape = self.shape.clone();
        shape[0] = end - start;
        self.gather(py, &(start * width..end * width).collect::<Vec<_>>(), shape)
    }
    pub(crate) fn concatenate(py: Python<'_>, arrays: &[&Self]) -> PyResult<Self> {
        crate::numeric_array::concatenate_ranks(
            &arrays
                .iter()
                .map(|a| a.shape.as_slice())
                .collect::<Vec<_>>(),
        )?;
        let mut values = Vec::new();
        for array in arrays {
            if array.shape.len() != 1 {
                return Err(PyValueError::new_err(
                    "object concatenate requires one-dimensional inputs",
                ));
            }
            values.try_reserve(array.values.len()).map_err(|_| {
                pyo3::exceptions::PyMemoryError::new_err("object concatenate allocation failed")
            })?;
            values.extend(array.values.iter().map(|v| v.clone_ref(py)));
        }
        Ok(Self {
            shape: vec![values.len()],
            values,
        })
    }
    /// Generic left insertion search preserves the source's previous-key bounds.
    pub(crate) fn searchsorted(&self, py: Python<'_>, queries: &Self) -> PyResult<Vec<usize>> {
        fn compare(left: &Bound<'_, PyAny>, right: &Bound<'_, PyAny>) -> PyResult<i8> {
            if left.lt(right)? {
                Ok(-1)
            } else if left.gt(right)? {
                Ok(1)
            } else {
                Ok(0)
            }
        }
        let mut result = Vec::new();
        let mut low = 0_usize;
        let mut high = self.values.len();
        let mut previous = queries.values.first();
        for key in &queries.values {
            if let Some(last) = previous {
                if compare(last.bind(py), key.bind(py))? < 0 {
                    high = self.values.len();
                } else {
                    low = 0;
                    high = high.saturating_add(1).min(self.values.len());
                }
            }
            previous = Some(key);
            while low < high {
                let middle = low + (high - low) / 2;
                if compare(self.values[middle].bind(py), key.bind(py))? < 0 {
                    low = middle + 1;
                } else {
                    high = middle;
                }
            }
            result.push(low);
        }
        Ok(result)
    }
    /// Preserve object-loop order and invoke each declared Python operator once.
    pub(crate) fn binary(
        &self,
        py: Python<'_>,
        rhs: &Self,
        operation: &str,
    ) -> PyResult<(Self, u8)> {
        let shape = broadcast::shape(&self.shape, &rhs.shape)
            .ok_or_else(|| crate::numeric_array::broadcast_error(&self.shape, &rhs.shape))?;
        let count = shape
            .iter()
            .try_fold(1_usize, |a, b| a.checked_mul(*b))
            .ok_or_else(|| PyValueError::new_err("object broadcast size overflow"))?;
        let operator = py.import("operator")?.getattr(operation)?;
        let mut values = Vec::new();
        values.try_reserve_exact(count).map_err(|_| {
            pyo3::exceptions::PyMemoryError::new_err("object result allocation failed")
        })?;
        let operation = matplotlib_gx_core::numeric::ObjectOperation::begin(count != 0)
            .map_err(|e| pyo3::exceptions::PyRuntimeError::new_err(e.to_string()))?;
        for index in 0..count {
            let left = self.values[broadcast::source_index(&self.shape, &shape, index)].bind(py);
            let right = rhs.values[broadcast::source_index(&rhs.shape, &shape, index)].bind(py);
            values.push(operator.call1((left, right))?.unbind());
        }
        let status = operation
            .finish()
            .map_err(|e| pyo3::exceptions::PyRuntimeError::new_err(e.to_string()))?;
        Ok((Self { shape, values }, status.bits()))
    }
}
