//! Mutable callback RGBA authority; each step observes the current NumPy declaration.
use super::numeric;
use matplotlib_gx_core::color::{
    composition,
    typed::{Buffer, Operation, Scalar, Storage, TypedError},
};
use pyo3::{
    exceptions::PyValueError,
    prelude::*,
    types::{PyFloat, PyInt},
};

fn publish(
    py: Python<'_>,
    event: matplotlib_gx_core::numeric::diagnostics::OperationEvent,
) -> PyResult<()> {
    if event.flags.bits() != 0 {
        py.import("matplotlib_gx.frontend.numeric_diagnostics")?
            .getattr("publish")?
            .call1((vec![(
                event.operation,
                event.flags.bits(),
                event.ignored_flags.bits(),
            )],))?;
    }
    Ok(())
}

#[pyclass(module = "matplotlib_gx._native")]
pub(crate) struct ColorComposition {
    rgba: Py<PyAny>,
    bad: Py<PyAny>,
    components: usize,
}
impl ColorComposition {
    pub(super) fn new(rgba: &Bound<'_, PyAny>, bad: &Bound<'_, PyAny>) -> Self {
        Self {
            rgba: rgba.clone().unbind(),
            bad: bad.clone().unbind(),
            components: 1,
        }
    }
    fn masks(&self, py: Python<'_>, shape: &[usize]) -> PyResult<Buffer> {
        numeric::read(&numeric::broadcast(
            py,
            &numeric::array(py, self.bad.bind(py))?,
            shape,
        )?)
    }
}
#[pymethods]
impl ColorComposition {
    fn accumulate(
        &mut self,
        py: Python<'_>,
        rgba: &Bound<'_, PyAny>,
        bad: &Bound<'_, PyAny>,
    ) -> PyResult<()> {
        let target = self.rgba.bind(py);
        for alpha in [false, true] {
            let mut current = numeric::read(target)?;
            let next = numeric::read(&numeric::broadcast(py, rgba, &current.shape)?)?;
            let event = composition::accumulate_part(&mut current, &next, alpha)
                .map_err(|e| numeric::error(py, e))?;
            numeric::write(py, target, &current)?;
            publish(py, event)?;
        }
        let current = numeric::read(target)?;
        let shape = &current.shape[..current.shape.len() - 1];
        let mut masks = self.masks(py, shape)?;
        let next = numeric::read(&numeric::broadcast(py, &numeric::array(py, bad)?, shape)?)?;
        for (a, b) in masks.values.iter_mut().zip(next.values) {
            *a = Scalar::Integer(i128::from(a.integer() != 0 || b.integer() != 0));
        }
        // Keep the first mask's storage and identity, matching ndarray |=.
        numeric::write(py, self.bad.bind(py), &masks)?;
        self.components += 1;
        Ok(())
    }

    #[pyo3(signature=(subtract,bad_color,alpha,clip,bytes))]
    fn finish<'py>(
        &self,
        py: Python<'py>,
        subtract: bool,
        bad_color: &Bound<'py, PyAny>,
        alpha: &Bound<'py, PyAny>,
        clip: bool,
        bytes: bool,
    ) -> PyResult<Bound<'py, PyAny>> {
        let target = self.rgba.bind(py);
        let mut current = numeric::read(target)?;
        let shape = current.shape[..current.shape.len().saturating_sub(1)].to_vec();
        if subtract {
            let event = composition::subtract_event(&mut current, self.components)
                .map_err(|e| numeric::error(py, e))?;
            numeric::write(py, target, &current)?;
            publish(py, event)?;
        }
        let bad_color = bad_color.call0()?.extract::<[f64; 4]>()?;
        current = numeric::read(target)?;
        let masks = self
            .masks(py, &shape)?
            .values
            .into_iter()
            .map(|v| v.integer() != 0)
            .collect::<Vec<_>>();
        composition::prepare(&mut current, &masks, 1, false, bad_color)
            .map_err(|e| numeric::error(py, e))?;
        numeric::write(py, target, &current)?;
        if clip {
            current = composition::clipped(&current).map_err(|e| numeric::error(py, e))?;
        }
        if !alpha.is_none() {
            let weak_float = !clip && alpha.is_exact_instance_of::<PyFloat>();
            let weak_integer = !clip && alpha.is_exact_instance_of::<PyInt>();
            let mut alpha = if weak_integer {
                let value = alpha
                    .extract::<i128>()
                    .map_err(|_| numeric::error(py, TypedError::Overflow))?;
                current
                    .storage
                    .weak_integer(Scalar::Integer(1), value, Operation::Multiply)
                    .map_err(|e| numeric::error(py, e))?;
                Buffer {
                    storage: current.storage,
                    shape: vec![],
                    values: vec![current.storage.cast(Scalar::Integer(value))],
                }
            } else {
                numeric::read(&numeric::array(py, alpha)?)?
            };
            if weak_float && matches!(current.storage, Storage::Float(_)) {
                alpha.storage = current.storage;
                alpha
                    .values
                    .iter_mut()
                    .for_each(|v| *v = current.storage.cast(*v));
            }
            if !alpha.shape.is_empty() && alpha.shape != shape {
                return Err(PyValueError::new_err(format!(
                    "alpha shape {:?} does not match X shape {:?}",
                    alpha.shape, shape
                )));
            }
            // User __array__ callbacks may mutate the still-shared output.
            if !clip {
                current = numeric::read(target)?;
            }
            let event = composition::opacity_event(&mut current, &alpha, clip)
                .map_err(|e| numeric::error(py, e))?;
            if !clip {
                numeric::write(py, target, &current)?;
            }
            publish(py, event)?;
        }
        if bytes {
            if !clip {
                return Err(numeric::error(py, TypedError::ClipBytes));
            }
            let (output, events) =
                composition::bytes_events(&current).map_err(|e| numeric::error(py, e))?;
            for event in events {
                publish(py, event)?;
            }
            current = output;
        }
        if clip {
            numeric::query(py, &current)
        } else {
            Ok(target.clone())
        }
    }
}
