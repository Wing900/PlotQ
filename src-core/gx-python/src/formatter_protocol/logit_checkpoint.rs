//! Stop source iteration at a diagnostic publication boundary before reading ahead.
use crate::{
    numeric_array::{self, Scalar},
    protocol::{required, value},
};
use matplotlib_gx_core::{
    numeric::{Precision, diagnostics::OperationEvent},
    solve::{
        axis::{
            logit_integer::{self, IntegerError},
            logit_numeric,
        },
        range::margin_integer::IntegerPrecision,
    },
};
use pyo3::{
    exceptions::{PyAttributeError, PyOverflowError, PyTypeError},
    prelude::*,
    types::{PyComplex, PyDict, PyFloat, PyInt},
};

struct Item {
    result: PyResult<bool>,
    diagnostics: Vec<OperationEvent>,
    continuation: Option<Py<super::logit_array::Checkpoint>>,
}
fn integer_error(error: IntegerError) -> PyErr {
    match error {
        IntegerError::UnsupportedFinite => PyTypeError::new_err(
            "ufunc 'isfinite' not supported for the input types, and the inputs could not be safely coerced to any supported types according to the casting rule ''safe''",
        ),
        IntegerError::UnsupportedRound => PyTypeError::new_err(
            "loop of ufunc does not support argument 0 of type int which has no callable rint method",
        ),
    }
}

fn item(input: &Bound<'_, PyAny>) -> PyResult<Item> {
    if input.cast::<numpy::PyUntypedArray>().is_ok() {
        if super::complex_extension::ufunc::overridden(input)? {
            return Ok(Item {
                result: super::complex_extension::ideal(input),
                diagnostics: Vec::new(),
                continuation: None,
            });
        }
        let outcome = super::logit_array::start(input)?;
        return Ok(Item {
            result: outcome.result,
            diagnostics: outcome.diagnostics,
            continuation: outcome.continuation,
        });
    }
    match input.getattr("dtype") {
        Ok(dtype) => {
            if !input.get_type().is(dtype.getattr("type")?) {
                return Ok(Item {
                    result: super::complex_extension::ideal(input),
                    diagnostics: Vec::new(),
                    continuation: None,
                });
            }
            if dtype.getattr("kind")?.extract::<String>()? == "c" {
                let outcome = super::logit_complex_scalar::ideal(input, true)?;
                return Ok(Item {
                    result: outcome.result,
                    diagnostics: outcome.diagnostics,
                    continuation: None,
                });
            }
            if dtype.getattr("kind")?.extract::<String>()? == "O" {
                return Err(integer_error(IntegerError::UnsupportedFinite));
            }
            let array = input
                .py()
                .import("numpy")?
                .getattr("asarray")?
                .call1((input,))?;
            let mut scalar = None;
            let declaration = numeric_array::visit(&array, |value| {
                scalar = Some(value);
                Ok(())
            })?;
            let scalar = scalar.ok_or_else(|| value("empty scalar declaration"))?;
            if let Scalar::Integer(value) = scalar {
                let storage =
                    IntegerPrecision::new((declaration.bytes * 8) as u32, declaration.kind == 'i')
                        .ok_or_else(|| value_error("unsupported scalar integer width"))?;
                let precision = match declaration.bytes {
                    1 => Precision::F16,
                    2 => Precision::F32,
                    _ => Precision::F64,
                };
                let phase = logit_integer::numpy_ideal(value, storage, precision);
                return Ok(Item {
                    result: phase.result.map_err(integer_error),
                    diagnostics: phase.diagnostics,
                    continuation: None,
                });
            }
            let precision = declaration
                .precision()
                .ok_or_else(|| value("unsupported scalar float precision"))?;
            let phase = logit_numeric::ideal(&[scalar.float_preserving_nan()], precision, true);
            Ok(Item {
                result: phase.result.map_err(super::error),
                diagnostics: phase.diagnostics,
                continuation: None,
            })
        }
        Err(error) if error.is_instance_of::<PyAttributeError>(input.py()) => {
            if input.is_instance_of::<PyComplex>() {
                if !input.get_type().is(input.py().get_type::<PyComplex>()) {
                    return Ok(Item {
                        result: super::complex_extension::ideal(input),
                        diagnostics: Vec::new(),
                        continuation: None,
                    });
                }
                let outcome = super::logit_complex_scalar::ideal(input, false)?;
                return Ok(Item {
                    result: outcome.result,
                    diagnostics: outcome.diagnostics,
                    continuation: None,
                });
            }
            if input.is_instance_of::<PyInt>() {
                let integer = match input.extract::<i128>() {
                    Ok(value) => value,
                    Err(error) if error.is_instance_of::<PyOverflowError>(input.py()) => {
                        return Ok(Item {
                            result: Err(integer_error(IntegerError::UnsupportedFinite)),
                            diagnostics: Vec::new(),
                            continuation: None,
                        });
                    }
                    Err(error) => return Err(error),
                };
                let phase = logit_integer::python_ideal(integer);
                Ok(Item {
                    result: phase.result.map_err(integer_error),
                    diagnostics: phase.diagnostics,
                    continuation: None,
                })
            } else if input.is_instance_of::<PyFloat>() {
                if !input.get_type().is(input.py().get_type::<PyFloat>()) {
                    return Ok(Item {
                        result: super::objects::float_ideal(input),
                        diagnostics: Vec::new(),
                        continuation: None,
                    });
                }
                let phase = logit_numeric::ideal(&[input.extract()?], Precision::F64, false);
                Ok(Item {
                    result: phase.result.map_err(super::error),
                    diagnostics: phase.diagnostics,
                    continuation: None,
                })
            } else {
                Err(integer_error(IntegerError::UnsupportedFinite))
            }
        }
        Err(error) => Err(error),
    }
}

// Avoid shadowing the protocol helper with an integer scalar binding.
fn value_error(message: &str) -> PyErr {
    value(message)
}

/// Consume until exhaustion, a false item, an error, or a callback publication.
/// The host retains the same iterator and resumes only after publishing events.
pub(super) fn query<'py>(d: &Bound<'py, PyDict>) -> PyResult<Bound<'py, PyDict>> {
    let mut terminal = Item {
        result: Ok(true),
        diagnostics: Vec::new(),
        continuation: None,
    };
    let mut resume = false;
    if let Some(checkpoint) = d.get_item("continuation")?.filter(|x| !x.is_none()) {
        let outcome = super::logit_array::resume(&checkpoint)?;
        terminal = Item {
            result: outcome.result,
            diagnostics: outcome.diagnostics,
            continuation: outcome.continuation,
        };
    }
    if terminal.diagnostics.is_empty() && matches!(terminal.result, Ok(true)) {
        for source in required(d, "locations")?.try_iter()? {
            terminal = item(&source?)?;
            if !terminal.diagnostics.is_empty() || !matches!(terminal.result, Ok(true)) {
                break;
            }
        }
    }
    if !terminal.diagnostics.is_empty() {
        resume = matches!(terminal.result, Ok(true));
    }
    let out = PyDict::new(d.py());
    out.set_item(
        "diagnostics",
        terminal
            .diagnostics
            .iter()
            .map(|e| (e.operation, e.flags.bits(), e.ignored_flags.bits()))
            .collect::<Vec<_>>(),
    )?;
    out.set_item("resume", resume)?;
    out.set_item("continuation", terminal.continuation)?;
    match terminal.result {
        Ok(ideal) => out.set_item("ideal", ideal)?,
        Err(error) => out.set_item("error", error.value(d.py()))?,
    }
    Ok(out)
}
