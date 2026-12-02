//! Immutable complex scalar predicates retain scalar diagnostic names.
use crate::{numeric_array, protocol::value};
use matplotlib_gx_core::{
    numeric::{
        Precision,
        diagnostics::{ErrorFlags, OperationEvent},
    },
    solve::axis::logit_array::{self as kernel, Value},
};
use pyo3::{
    exceptions::{PyOverflowError, PyTypeError},
    prelude::*,
};

pub(super) struct Outcome {
    pub(super) result: PyResult<bool>,
    pub(super) diagnostics: Vec<OperationEvent>,
}

fn event(
    events: &mut Vec<OperationEvent>,
    operation: &'static str,
    flags: ErrorFlags,
    numpy_scalar: bool,
) {
    if numpy_scalar && flags != ErrorFlags::NONE {
        events.push(OperationEvent {
            operation,
            flags,
            ignored_flags: ErrorFlags::NONE,
        });
    }
}

fn python_absolute(value: Value, numpy_scalar: bool) -> PyResult<()> {
    if !numpy_scalar
        && let Value::Complex(real, imaginary, _) = value
        && real.is_finite()
        && imaginary.is_finite()
        && real.hypot(imaginary).is_infinite()
    {
        return Err(PyOverflowError::new_err("absolute value too large"));
    }
    Ok(())
}

pub(super) fn ideal(source: &Bound<'_, PyAny>, numpy_scalar: bool) -> PyResult<Outcome> {
    let array = source
        .py()
        .import("numpy")?
        .getattr("asarray")?
        .call1((source,))?;
    let bytes: usize = array.getattr("dtype")?.getattr("itemsize")?.extract()?;
    let precision = if bytes == 8 {
        Precision::F32
    } else {
        Precision::F64
    };
    let mut stored = None;
    numeric_array::visit_complex(&array, |entry| {
        stored = Some(Value::Complex(
            entry.real.arithmetic_float(),
            entry.imaginary.arithmetic_float(),
            precision,
        ));
        Ok(())
    })?;
    let stored = stored.ok_or_else(|| value("empty complex scalar"))?;
    let mut diagnostics = Vec::new();
    if let Err(error) = python_absolute(stored, numpy_scalar) {
        return Ok(Outcome {
            result: Err(error),
            diagnostics,
        });
    }
    let first = kernel::decade(stored, true);
    diagnostics.extend(first.diagnostics);
    if first.result.map_err(super::error)? {
        return Ok(Outcome {
            result: Ok(true),
            diagnostics,
        });
    }
    let (complement, flags) = kernel::complement(stored);
    event(&mut diagnostics, "scalar subtract", flags, numpy_scalar);
    if let Err(error) = python_absolute(complement, numpy_scalar) {
        return Ok(Outcome {
            result: Err(error),
            diagnostics,
        });
    }
    let second = kernel::decade(complement, true);
    diagnostics.extend(second.diagnostics);
    if second.result.map_err(super::error)? {
        return Ok(Outcome {
            result: Ok(true),
            diagnostics,
        });
    }
    let (_, flags) = kernel::doubled(stored);
    event(&mut diagnostics, "scalar multiply", flags, numpy_scalar);
    let name = source.get_type().name()?.to_string();
    let name = if numpy_scalar {
        format!("numpy.{name}")
    } else {
        name
    };
    Ok(Outcome {
        result: Err(PyTypeError::new_err(format!(
            "type {name} doesn't define __round__ method"
        ))),
        diagnostics,
    })
}
