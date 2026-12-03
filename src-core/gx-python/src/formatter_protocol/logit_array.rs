//! Array operands resume after callbacks before rereading original storage.
use crate::{numeric_array, protocol::value};
use matplotlib_gx_core::{
    numeric::{
        Precision,
        diagnostics::{ErrorFlags, OperationEvent},
    },
    solve::{
        axis::logit_array::{self as kernel, Value},
        range::margin_integer::IntegerPrecision,
    },
};
use pyo3::{
    exceptions::{PyTypeError, PyValueError},
    prelude::*,
};

#[derive(Clone)]
enum Phase {
    Original,
    Complement,
    CheckComplement(Vec<Value>, bool),
    Multiply,
    RoundFirst(Value),
    MultiplySecond,
    RoundSecond(Value),
}

#[pyclass(frozen, module = "matplotlib_gx._native")]
pub(super) struct Checkpoint {
    source: Py<PyAny>,
    phase: Phase,
}

pub(super) struct Outcome {
    pub(super) result: PyResult<bool>,
    pub(super) diagnostics: Vec<OperationEvent>,
    pub(super) continuation: Option<Py<Checkpoint>>,
}

fn read(source: &Bound<'_, PyAny>) -> PyResult<Vec<Value>> {
    let kind: String = source.getattr("dtype")?.getattr("kind")?.extract()?;
    if kind == "O" {
        return Err(PyTypeError::new_err(
            "ufunc 'isfinite' not supported for the input types, and the inputs could not be safely coerced to any supported types according to the casting rule ''safe''",
        ));
    }
    let bytes: u32 = source.getattr("dtype")?.getattr("itemsize")?.extract()?;
    let mut values = Vec::new();
    if kind == "c" {
        let precision = if bytes == 8 {
            Precision::F32
        } else {
            Precision::F64
        };
        numeric_array::visit_complex(source, |value: numeric_array::ComplexScalar| {
            values.push(Value::Complex(
                value.real.arithmetic_float(),
                value.imaginary.arithmetic_float(),
                precision,
            ));
            Ok(())
        })?;
    } else {
        let precision = match bytes {
            2 => Precision::F16,
            4 => Precision::F32,
            _ => Precision::F64,
        };
        let integer = IntegerPrecision::new(bytes * 8, kind == "i");
        numeric_array::visit(source, |entry| {
            values.push(match entry {
                numeric_array::Scalar::Integer(raw) => Value::Integer(
                    raw,
                    integer.ok_or_else(|| value("invalid integer storage"))?,
                ),
                _ => Value::Real(entry.arithmetic_float(), precision),
            });
            Ok(())
        })?;
    }
    Ok(values)
}

fn one(values: &[Value]) -> PyResult<Value> {
    match values {
        [value] => Ok(*value),
        [] => Err(PyValueError::new_err(
            "The truth value of an empty array is ambiguous. Use `array.size > 0` to check that an array is not empty.",
        )),
        _ => Err(PyValueError::new_err(
            "The truth value of an array with more than one element is ambiguous. Use a.any() or a.all()",
        )),
    }
}

fn events(operation: &'static str, flags: ErrorFlags) -> Vec<OperationEvent> {
    if flags == ErrorFlags::NONE {
        Vec::new()
    } else {
        vec![OperationEvent {
            operation,
            flags,
            ignored_flags: ErrorFlags::NONE,
        }]
    }
}

fn advance(source: &Bound<'_, PyAny>, mut phase: Phase) -> PyResult<Outcome> {
    loop {
        let diagnostics = match phase {
            Phase::Original => {
                let stage = kernel::decade(one(&read(source)?)?, false);
                if stage.result.map_err(super::error)? {
                    return Ok(Outcome {
                        result: Ok(true),
                        diagnostics: stage.diagnostics,
                        continuation: None,
                    });
                }
                phase = Phase::Complement;
                stage.diagnostics
            }
            Phase::Complement => {
                let mut flags = ErrorFlags::NONE;
                let values = read(source)?
                    .into_iter()
                    .map(|value| {
                        let (value, status) = kernel::complement(value);
                        flags = flags.union(status);
                        value
                    })
                    .collect();
                phase = Phase::CheckComplement(
                    values,
                    source.getattr("ndim")?.extract::<usize>()? == 0,
                );
                events("subtract", flags)
            }
            Phase::CheckComplement(values, scalar_absolute) => {
                let stage = kernel::decade(one(&values)?, scalar_absolute);
                if stage.result.map_err(super::error)? {
                    return Ok(Outcome {
                        result: Ok(true),
                        diagnostics: stage.diagnostics,
                        continuation: None,
                    });
                }
                phase = Phase::Multiply;
                stage.diagnostics
            }
            Phase::Multiply | Phase::MultiplySecond => {
                let second = matches!(phase, Phase::MultiplySecond);
                let scalar_result = source.getattr("ndim")?.extract::<usize>()? == 0;
                let mut flags = ErrorFlags::NONE;
                let mut result = None;
                for value in read(source)? {
                    let (value, status) = kernel::doubled(value);
                    flags = flags.union(status);
                    result = Some(value);
                }
                if !scalar_result {
                    return Ok(Outcome {
                        result: Err(PyTypeError::new_err(
                            "type numpy.ndarray doesn't define __round__ method",
                        )),
                        diagnostics: events("multiply", flags),
                        continuation: None,
                    });
                }
                let result = result.ok_or_else(|| value("empty scalar multiplication"))?;
                phase = if second {
                    Phase::RoundSecond(result)
                } else {
                    Phase::RoundFirst(result)
                };
                events("multiply", flags)
            }
            Phase::RoundFirst(value) => {
                let close = match value {
                    Value::Integer(_, _) => true,
                    Value::Real(raw, _) => {
                        if raw.is_nan() {
                            return Err(super::error(matplotlib_gx_core::solve::axis::formatter_stages::StageError::NanInteger));
                        }
                        if raw.is_infinite() {
                            return Err(super::error(matplotlib_gx_core::solve::axis::formatter_stages::StageError::InfiniteInteger));
                        }
                        let rounded = raw.round_ties_even();
                        (raw - rounded).abs() <= 1e-9 * raw.abs().max(rounded.abs())
                    }
                    Value::Complex(_, _, precision) => {
                        return Err(PyTypeError::new_err(format!(
                            "type numpy.complex{} doesn't define __round__ method",
                            if precision == Precision::F32 { 64 } else { 128 }
                        )));
                    }
                };
                if !close {
                    return Ok(Outcome {
                        result: Ok(false),
                        diagnostics: Vec::new(),
                        continuation: None,
                    });
                }
                phase = Phase::MultiplySecond;
                Vec::new()
            }
            Phase::RoundSecond(value) => {
                let ideal = match value {
                    Value::Integer(raw, _) => raw == 1,
                    Value::Real(raw, _) => {
                        if raw.is_nan() {
                            return Err(super::error(matplotlib_gx_core::solve::axis::formatter_stages::StageError::NanInteger));
                        }
                        if raw.is_infinite() {
                            return Err(super::error(matplotlib_gx_core::solve::axis::formatter_stages::StageError::InfiniteInteger));
                        }
                        raw.round_ties_even() == 1.
                    }
                    Value::Complex(_, _, _) => {
                        return Err(PyTypeError::new_err("complex integer conversion"));
                    }
                };
                return Ok(Outcome {
                    result: Ok(ideal),
                    diagnostics: Vec::new(),
                    continuation: None,
                });
            }
        };
        if !diagnostics.is_empty() {
            return Ok(Outcome {
                result: Ok(true),
                diagnostics,
                continuation: Some(Py::new(
                    source.py(),
                    Checkpoint {
                        source: source.clone().unbind(),
                        phase,
                    },
                )?),
            });
        }
    }
}

pub(super) fn start(source: &Bound<'_, PyAny>) -> PyResult<Outcome> {
    advance(source, Phase::Original)
}

/// One callback-free base-array decade predicate, sharing the existing reader.
pub(super) fn single_decade(
    source: &Bound<'_, PyAny>,
) -> PyResult<matplotlib_gx_core::solve::axis::formatter_stages::Stage<bool>> {
    let value = one(&read(source)?)?;
    Ok(kernel::decade(value, false))
}
pub(super) fn resume(checkpoint: &Bound<'_, PyAny>) -> PyResult<Outcome> {
    let checkpoint: PyRef<'_, Checkpoint> = checkpoint.extract()?;
    advance(
        checkpoint.source.bind(checkpoint.py()),
        checkpoint.phase.clone(),
    )
}
