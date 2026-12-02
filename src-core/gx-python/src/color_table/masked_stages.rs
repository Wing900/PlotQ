//! Masked operation ownership; each method releases borrows before diagnostic publication.
use super::{bivariate, numeric};
use matplotlib_gx_core::{
    color::{
        masked::stages::{self, Evaluation, Kind, Value},
        typed::{Buffer, Scalar, Storage},
    },
    numeric::diagnostics::{BinaryOperation, ErrorFlags, OperationEvent},
};
use pyo3::{exceptions::PyValueError, prelude::*};

type Event = (&'static str, u8, u8);
fn status(event: OperationEvent) -> Event {
    (
        event.operation,
        event.flags.bits(),
        event.ignored_flags.bits(),
    )
}
#[pyclass(module = "matplotlib_gx._native")]
pub(crate) struct MaskedStage {
    value: Value,
    event: Event,
}
impl From<Evaluation> for MaskedStage {
    fn from(value: Evaluation) -> Self {
        Self {
            value: value.value,
            event: status(value.event),
        }
    }
}
pub(super) fn values(py: Python<'_>, source: &Bound<'_, PyAny>) -> PyResult<MaskedStage> {
    let mask = source.getattr("mask")?;
    let coordinate = bivariate::coordinate(py, &source.getattr("data")?, &mask)?;
    Ok(MaskedStage {
        value: Value {
            data: coordinate.data,
            mask: coordinate.mask,
            explicit_mask: !mask.is(&py.import("numpy")?.getattr("ma")?.getattr("nomask")?),
            kind: Kind::Masked,
        },
        event: ("cast", 0, 0),
    })
}
pub(super) fn scalar(value: f64) -> MaskedStage {
    MaskedStage {
        value: Value::scalar(value),
        event: ("cast", 0, 0),
    }
}
#[pymethods]
impl MaskedStage {
    fn event(&self) -> Event {
        self.event
    }
    fn binary(&self, py: Python<'_>, rhs: &MaskedStage, operation: &str) -> PyResult<Self> {
        let operation = match operation {
            "subtract" => BinaryOperation::Subtract,
            "add" => BinaryOperation::Add,
            "multiply" => BinaryOperation::Multiply,
            "divide" => BinaryOperation::Divide,
            _ => return Err(PyValueError::new_err("unknown masked operation")),
        };
        stages::binary(&self.value, &rhs.value, operation)
            .map(Self::from)
            .map_err(|e| {
                if matches!(e, matplotlib_gx_core::color::typed::TypedError::Shape) {
                    let format_shape = |shape: &[usize]| {
                        let entries = shape
                            .iter()
                            .map(usize::to_string)
                            .collect::<Vec<_>>()
                            .join(",");
                        format!("({entries}{})", if shape.len() == 1 { "," } else { "" })
                    };
                    PyValueError::new_err(format!(
                        "operands could not be broadcast together with shapes {} {} ",
                        format_shape(&self.value.data.shape),
                        format_shape(&rhs.value.data.shape)
                    ))
                } else {
                    numeric::error(py, e)
                }
            })
    }
    fn restore(&mut self, py: Python<'_>, left: &MaskedStage, right: &MaskedStage) -> PyResult<()> {
        stages::restore_binary(&mut self.value, &left.value, &right.value)
            .map_err(|e| numeric::error(py, e))
    }
    fn square(&self, py: Python<'_>) -> PyResult<Self> {
        stages::square(&self.value)
            .map(Self::from)
            .map_err(|e| numeric::error(py, e))
    }
    fn finish_square(&mut self, py: Python<'_>, source: &MaskedStage) -> PyResult<()> {
        stages::finish_square(&mut self.value, &source.value).map_err(|e| numeric::error(py, e))
    }
    fn sqrt(&self, py: Python<'_>) -> PyResult<Self> {
        stages::sqrt(&self.value)
            .map(Self::from)
            .map_err(|e| numeric::error(py, e))
    }
    fn finish_sqrt(&mut self, py: Python<'_>, source: &MaskedStage) -> PyResult<()> {
        stages::finish_sqrt(&mut self.value, &source.value).map_err(|e| numeric::error(py, e))
    }
    fn divide_domain(
        &mut self,
        py: Python<'_>,
        left: &MaskedStage,
        right: &MaskedStage,
    ) -> PyResult<()> {
        stages::divide_domain(&mut self.value, &left.value, &right.value)
            .map_err(|e| numeric::error(py, e))
    }
    fn restore_product(&self, py: Python<'_>, left: &MaskedStage) -> PyResult<Self> {
        stages::divide_restore_product(&self.value, &left.value)
            .map(Self::from)
            .map_err(|e| numeric::error(py, e))
    }
    fn restore_add(&mut self, py: Python<'_>, product: &MaskedStage) -> PyResult<Event> {
        stages::divide_restore_add(&mut self.value, &product.value)
            .map(status)
            .map_err(|e| numeric::error(py, e))
    }
    fn scalar_result(&self) -> bool {
        self.value.data.shape.is_empty()
    }
    fn outside(&self) -> MaskedSelection {
        MaskedSelection {
            invalid: self.value.kind == Kind::Constant,
            masked_index: self.value.kind != Kind::Plain,
            mask: self.value.mask.clone(),
            values: self
                .value
                .data
                .values
                .iter()
                .map(|v| v.float() > 0.25)
                .collect(),
            shape: self.value.data.shape.clone(),
        }
    }
    fn take(&self, py: Python<'_>, selection: &MaskedSelection) -> PyResult<Self> {
        selection.validate()?;
        selection.check_shape(&self.value.data.shape)?;
        Ok(Self {
            value: stages::selected(&self.value, &selection.values)
                .map_err(|e| numeric::error(py, e))?,
            event: ("cast", 0, 0),
        })
    }
}
#[pyclass(module = "matplotlib_gx._native")]
pub(crate) struct MaskedSelection {
    invalid: bool,
    masked_index: bool,
    mask: Vec<bool>,
    values: Vec<bool>,
    shape: Vec<usize>,
}
impl MaskedSelection {
    fn check_shape(&self, shape: &[usize]) -> PyResult<()> {
        if self.shape.len() > shape.len() {
            return Err(pyo3::exceptions::PyIndexError::new_err(format!(
                "too many indices for array: array is {}-dimensional, but {} were indexed",
                shape.len(),
                self.shape.len()
            )));
        }
        for (axis, (&size, &boolean)) in shape.iter().zip(&self.shape).enumerate() {
            if size != boolean && boolean != 0 {
                return Err(pyo3::exceptions::PyIndexError::new_err(format!(
                    "boolean index did not match indexed array along axis {axis}; size of axis is {size} but size of corresponding boolean axis is {boolean}"
                )));
            }
        }
        Ok(())
    }
    fn validate(&self) -> PyResult<()> {
        if self.invalid {
            Err(pyo3::exceptions::PyIndexError::new_err(
                "arrays used as indices must be of integer (or boolean) type",
            ))
        } else {
            Ok(())
        }
    }
}
#[pymethods]
impl MaskedSelection {
    fn assign(
        &self,
        py: Python<'_>,
        target: &Bound<'_, PyAny>,
        source: &MaskedStage,
    ) -> PyResult<MaskedAssignment> {
        self.validate()?;
        let data = target.getattr("data")?;
        let old_mask = target.getattr("mask")?;
        let explicit = !old_mask.is(&py.import("numpy")?.getattr("ma")?.getattr("nomask")?);
        let hard = explicit && target.getattr("hardmask")?.extract::<bool>()?;
        let mut target_value = bivariate::coordinate(py, &data, &old_mask)?;
        self.check_shape(&target_value.data.shape)?;
        let count = self.values.iter().filter(|v| **v).count();
        if source.value.data.values.len() != count && source.value.data.values.len() != 1 {
            return Err(PyValueError::new_err("masked assignment size mismatch"));
        }
        let mut index = 0;
        let mut flags = ErrorFlags::NONE;
        let mut masks = vec![false; target_value.data.values.len()];
        for (row, selected) in self.values.iter().enumerate() {
            if *selected {
                let input =
                    if source.value.data.shape.is_empty() || source.value.data.values.len() == 1 {
                        0
                    } else {
                        index
                    };
                let value = source.value.data.values[input];
                if !hard || !target_value.mask[row] || self.mask[row] {
                    flags = flags.union(target_value.data.storage.cast_flags(value));
                    target_value.data.values[row] = target_value.data.storage.cast(value);
                }
                masks[row] = source.value.mask[input];
                index += 1;
            }
        }
        let selected = if self.values.is_empty() {
            vec![false; target_value.data.values.len()]
        } else {
            self.values.clone()
        };
        let written = selected
            .iter()
            .zip(&target_value.mask)
            .enumerate()
            .map(|(row, (selected, masked))| *selected && (!hard || !masked || self.mask[row]))
            .collect::<Vec<_>>();
        numeric::write_selected(py, &data, &target_value.data, Some(&written))?;
        Ok(MaskedAssignment {
            target: target.clone().unbind(),
            old_mask: if explicit {
                Some(old_mask.unbind())
            } else {
                None
            },
            shape: target_value.data.shape,
            selection: selected,
            masks,
            update: !hard
                && (explicit || source.value.explicit_mask)
                && !(explicit && self.masked_index && source.value.kind == Kind::Plain),
            event: ("cast", flags.bits(), 10),
        })
    }
}
#[pyclass(module = "matplotlib_gx._native")]
struct MaskedAssignment {
    target: Py<PyAny>,
    old_mask: Option<Py<PyAny>>,
    shape: Vec<usize>,
    selection: Vec<bool>,
    masks: Vec<bool>,
    update: bool,
    event: Event,
}
#[pymethods]
impl MaskedAssignment {
    fn event(&self) -> Event {
        self.event
    }
    fn finish(&self, py: Python<'_>) -> PyResult<()> {
        if !self.update {
            return Ok(());
        }
        let mut mask = if let Some(old) = &self.old_mask {
            numeric::read(old.bind(py))?
        } else {
            Buffer {
                storage: Storage::Bool,
                shape: self.shape.clone(),
                values: vec![Scalar::Integer(0); self.selection.len()],
            }
        };
        if mask.values.len() != self.selection.len() {
            return Err(PyValueError::new_err(
                "mask shape changed during assignment",
            ));
        }
        for ((entry, selected), value) in
            mask.values.iter_mut().zip(&self.selection).zip(&self.masks)
        {
            if *selected {
                *entry = Scalar::Integer(i128::from(*value));
            }
        }
        if let Some(old) = &self.old_mask {
            numeric::write(py, old.bind(py), &mask)
        } else {
            self.target
                .bind(py)
                .setattr("_mask", numeric::query(py, &mask)?)
        }
    }
}
