//! Object-dtype LUT stages preserve the explicit Python number protocol.
//! Native code owns shape, traversal, selection and operation sequencing.
use super::lut_stages::{Event, LutArray};
use crate::numeric_objects::Array;
use matplotlib_gx_core::color::{
    array::values::Array as NumericArray,
    typed::{Buffer, Scalar, Storage},
};
use matplotlib_gx_core::numeric::Precision;
use pyo3::{
    exceptions::{PyIndexError, PyValueError},
    prelude::*,
};

#[pyclass(module = "matplotlib_gx._native")]
pub(crate) struct ObjectLut {
    pub(super) values: Array,
    event: Event,
}
impl ObjectLut {
    fn owned(values: Array) -> Self {
        Self {
            values,
            event: ("cast", 0, 0),
        }
    }
    fn copied(&self, py: Python<'_>) -> PyResult<Self> {
        self.values
            .gather(
                py,
                &(0..self.values.values.len()).collect::<Vec<_>>(),
                self.values.shape.clone(),
            )
            .map(Self::owned)
    }
}
#[pymethods]
impl ObjectLut {
    fn object_dtype(&self) -> bool {
        true
    }
    fn event(&self) -> Event {
        self.event
    }
    fn prepare_operand(
        &self,
        _rhs: &Self,
        _operation: &str,
        _buffer_size: usize,
    ) -> (i8, Option<Self>) {
        (0, None)
    }
    fn column(&self, py: Python<'_>, index: usize) -> PyResult<Self> {
        self.values.column(py, index).map(Self::owned)
    }
    fn interior(&self, py: Python<'_>) -> PyResult<Self> {
        let n = self.values.shape.first().copied().unwrap_or(0);
        self.values
            .slice(py, 1.min(n), n.saturating_sub(1).max(1.min(n)))
            .map(Self::owned)
    }
    fn endpoints(&self, py: Python<'_>) -> PyResult<()> {
        let first = self.values.values.first().ok_or_else(|| {
            PyIndexError::new_err("index 0 is out of bounds for axis 0 with size 0")
        })?;
        let last = self.values.values.last().ok_or_else(|| {
            PyIndexError::new_err("index -1 is out of bounds for axis 0 with size 0")
        })?;
        if first.bind(py).ne(0_f64)? || last.bind(py).ne(1_f64)? {
            return Err(PyValueError::new_err(
                "data mapping points must start with x=0 and end with x=1",
            ));
        }
        Ok(())
    }
    fn differences(&self, py: Python<'_>) -> PyResult<Self> {
        let n = self.values.values.len();
        let high = self.values.slice(py, 1.min(n), n)?;
        let low = self.values.slice(py, 0, n.saturating_sub(1))?;
        high.binary(py, &low, "sub").map(|(values, flags)| Self {
            values,
            event: ("subtract", flags, 0),
        })
    }
    fn decreasing(&self, py: Python<'_>) -> PyResult<(bool, Event)> {
        let mut any = false;
        for value in &self.values.values {
            any |= value.bind(py).lt(0_i32)?;
        }
        Ok((any, ("less", 0, 0)))
    }
    fn endpoint<'py>(
        &self,
        py: Python<'py>,
        last: bool,
        scalar: bool,
    ) -> PyResult<Bound<'py, PyAny>> {
        let n = self.values.values.len();
        if n == 0 {
            return Err(PyIndexError::new_err(format!(
                "index {} is out of bounds for axis 0 with size 0",
                if last { -1 } else { 0 }
            )));
        }
        let index = if last { n - 1 } else { 0 };
        if scalar {
            let value = py
                .import("numpy")?
                .call_method1("array", (self.values.values[index].bind(py),))?;
            return declaration(&value);
        }
        Py::new(py, Self::owned(self.values.gather(py, &[index], vec![1])?))
            .map(|v| v.into_bound(py).into_any())
    }
    fn search(&self, py: Python<'_>, queries: &Self) -> PyResult<ObjectIndices> {
        let indices = self.values.searchsorted(py, &queries.values)?;
        let mut shape = queries.values.shape.clone();
        let rows = shape
            .first()
            .copied()
            .ok_or_else(|| PyValueError::new_err("object search requires array queries"))?;
        let width = shape[1..].iter().product::<usize>();
        let start = 1.min(rows);
        let end = rows.saturating_sub(1).max(start);
        shape[0] = end - start;
        Ok(ObjectIndices {
            indices: indices[start * width..end * width].to_vec(),
            shape,
        })
    }
    fn as_float(&self, py: Python<'_>) -> PyResult<LutArray> {
        let float = py.get_type::<pyo3::types::PyFloat>();
        let values = self
            .values
            .values
            .iter()
            .map(|v| {
                float
                    .call1((v.bind(py),))?
                    .extract::<f64>()
                    .map(Scalar::Float)
            })
            .collect::<PyResult<Vec<_>>>()?;
        Ok(LutArray::owned(NumericArray::from(Buffer {
            storage: Storage::Float(Precision::F64),
            shape: self.values.shape.clone(),
            values,
        })))
    }
    fn declared_shape(&self) -> Vec<usize> {
        self.values.shape.clone()
    }
    fn weak_operand<'py>(&self, value: &Bound<'py, PyAny>) -> (Bound<'py, PyAny>, Event) {
        (value.clone(), ("cast", 0, 0))
    }
    fn binary(&self, py: Python<'_>, rhs: &Self, operation: &str) -> PyResult<Self> {
        let method = match operation {
            "add" => "add",
            "subtract" => "sub",
            "multiply" => "mul",
            "divide" => "truediv",
            _ => return Err(PyValueError::new_err("unknown object LUT operation")),
        };
        self.values
            .binary(py, &rhs.values, method)
            .map(|(values, flags)| Self {
                values,
                event: (
                    match method {
                        "sub" => "subtract",
                        "mul" => "multiply",
                        "truediv" => "divide",
                        _ => "add",
                    },
                    flags,
                    0,
                ),
            })
    }
    fn power(&self, py: Python<'_>, rhs: &Self) -> PyResult<Self> {
        self.values
            .binary(py, &rhs.values, "pow")
            .map(|(values, flags)| Self {
                values,
                event: ("power", flags, 0),
            })
    }
    fn promote_double(&self) -> Event {
        ("cast", 0, 0)
    }
    fn concatenate(&self, py: Python<'_>, middle: &Self, last: &Self) -> PyResult<Self> {
        Array::concatenate(py, &[&self.values, &middle.values, &last.values]).map(Self::owned)
    }
    fn clip(&mut self, py: Python<'_>) -> PyResult<Event> {
        let operation =
            matplotlib_gx_core::numeric::ObjectOperation::begin(!self.values.values.is_empty())
                .map_err(|e| pyo3::exceptions::PyRuntimeError::new_err(e.to_string()))?;
        // Object clip is a sequential maximum then minimum protocol. Equality
        // selects the original object and therefore preserves identity.
        for item in &mut self.values.values {
            if !item.bind(py).ge(0_f64)? {
                *item = 0_f64.into_pyobject(py)?.into_any().unbind();
            }
            if !item.bind(py).le(1_f64)? {
                *item = 1_f64.into_pyobject(py)?.into_any().unbind();
            }
        }
        Ok((
            "clip",
            operation
                .finish()
                .map_err(|e| pyo3::exceptions::PyRuntimeError::new_err(e.to_string()))?
                .bits(),
            0,
        ))
    }
    fn query<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        self.values.query(py)
    }
}

/// Structural object declaration or the existing typed owner, never a numerical fallback.
pub(super) fn declaration<'py>(source: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    let py = source.py();
    if source
        .getattr("dtype")?
        .getattr("kind")?
        .extract::<String>()?
        == "O"
    {
        return Py::new(py, ObjectLut::owned(Array::read(source)?))
            .map(|v| v.into_bound(py).into_any());
    }
    Py::new(py, super::lut_stages::values(source)?).map(|v| v.into_bound(py).into_any())
}
#[pyclass(module = "matplotlib_gx._native")]
pub(crate) struct ObjectIndices {
    indices: Vec<usize>,
    shape: Vec<usize>,
}
#[pymethods]
impl ObjectIndices {
    fn take<'py>(
        &self,
        py: Python<'py>,
        source: &Bound<'py, PyAny>,
        previous: bool,
    ) -> PyResult<Bound<'py, PyAny>> {
        let object = source.extract::<PyRef<'_, ObjectLut>>().ok();
        let numeric = if object.is_none() {
            Some(source.extract::<PyRef<'_, LutArray>>()?)
        } else {
            None
        };
        let size = object.as_ref().map_or_else(
            || numeric.as_ref().map_or(0, |v| v.values.real().values.len()),
            |v| v.values.values.len(),
        );
        let indices = self
            .indices
            .iter()
            .map(|&i| {
                let signed = i as i128 - if previous { 1 } else { 0 };
                let index = if signed < 0 {
                    signed + size as i128
                } else {
                    signed
                };
                if index < 0 || index >= size as i128 {
                    return Err(PyIndexError::new_err(format!(
                        "index {signed} is out of bounds for axis 0 with size {size}"
                    )));
                }
                Ok(index as usize)
            })
            .collect::<PyResult<Vec<_>>>()?;
        if let Some(object) = object {
            return Py::new(
                py,
                ObjectLut::owned(object.values.gather(py, &indices, self.shape.clone())?),
            )
            .map(|v| v.into_bound(py).into_any());
        }
        let source = numeric.ok_or_else(|| PyValueError::new_err("missing LUT source"))?;
        let values = source
            .values
            .gather(&indices, self.shape.clone())
            .map_err(|e| super::numeric::error(py, e))?;
        Py::new(py, LutArray::owned(values)).map(|v| v.into_bound(py).into_any())
    }
}

pub(super) fn convert(source: &Bound<'_, PyAny>) -> PyResult<ObjectLut> {
    let py = source.py();
    if let Ok(object) = source.extract::<PyRef<'_, ObjectLut>>() {
        return object.copied(py);
    }
    let numeric = source.extract::<PyRef<'_, LutArray>>()?;
    let buffer = numeric.values.real();
    let mut values = Vec::new();
    let mut flags = 0_u8;
    for (index, value) in buffer.values.iter().enumerate() {
        let mut floating = if matches!(buffer.storage, Storage::Float(_)) {
            value.float()
        } else {
            0.
        };
        if buffer.storage == Storage::Float(Precision::F32) {
            let cast = matplotlib_gx_core::numeric::float_storage::cast_widened_single(floating);
            floating = cast.value;
            flags |= cast.flags.bits();
        }
        let object = if let Some(imaginary) = numeric.values.imaginary() {
            let mut component = imaginary[index];
            if buffer.storage == Storage::Float(Precision::F32) {
                let cast =
                    matplotlib_gx_core::numeric::float_storage::cast_widened_single(component);
                component = cast.value;
                flags |= cast.flags.bits();
            }
            pyo3::types::PyComplex::from_doubles(py, floating, component)
                .into_any()
                .unbind()
        } else {
            match buffer.storage {
                Storage::Bool => (value.integer() != 0)
                    .into_pyobject(py)?
                    .to_owned()
                    .into_any()
                    .unbind(),
                Storage::Signed(_) | Storage::Unsigned(_) => {
                    value.integer().into_pyobject(py)?.into_any().unbind()
                }
                Storage::Float(_) => pyo3::types::PyFloat::new(py, floating).into_any().unbind(),
            }
        };
        values.push(object);
    }
    Ok(ObjectLut {
        values: Array {
            shape: buffer.shape.clone(),
            values,
        },
        event: ("cast", flags, 0),
    })
}
