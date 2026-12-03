//! Explicit Python complex-subclass operators; numeric leaf stages remain native.
#[path = "extension_ufunc.rs"]
pub(super) mod ufunc;
use crate::{numeric_array, protocol::value};
use matplotlib_gx_core::{numeric::Precision, solve::axis::logit_array};
use pyo3::{
    exceptions::{PyOverflowError, PyTypeError, PyValueError},
    prelude::*,
    types::{PyComplex, PyComplexMethods, PyFloat, PyFloatMethods},
};

fn scalar(source: &Bound<'_, PyAny>) -> PyResult<(f64, f64, Precision, bool)> {
    if let Ok(v) = source.cast::<PyComplex>() {
        return Ok((v.real(), v.imag(), Precision::F64, true));
    }
    if let Ok(v) = source.cast::<PyFloat>() {
        return Ok((v.value(), 0., Precision::F64, false));
    }
    let array = source
        .py()
        .import("numpy")?
        .call_method1("asarray", (source,))?;
    let dtype = array.getattr("dtype")?;
    let kind: char = dtype.getattr("kind")?.extract()?;
    let bytes: usize = dtype.getattr("itemsize")?.extract()?;
    let precision = if bytes == 8 && kind == 'c' || bytes == 4 && kind == 'f' {
        Precision::F32
    } else if (bytes == 2 && kind == 'f') || (bytes == 1 && matches!(kind, 'i' | 'u' | 'b')) {
        Precision::F16
    } else if bytes == 2 && matches!(kind, 'i' | 'u') {
        Precision::F32
    } else {
        Precision::F64
    };
    let mut result = None;
    if kind == 'c' {
        numeric_array::visit_complex(&array, |entry| {
            result = Some((
                entry.real.arithmetic_float(),
                entry.imaginary.arithmetic_float(),
                precision,
                true,
            ));
            Ok(())
        })?;
    } else {
        numeric_array::visit(&array, |entry| {
            result = Some((entry.arithmetic_float(), 0., precision, false));
            Ok(())
        })?;
    }
    result.ok_or_else(|| value("empty scalar extension result"))
}

fn decade(source: &Bound<'_, PyAny>) -> PyResult<bool> {
    if ufunc::overridden(source)? {
        if !ufunc::unary("isfinite", source)?.is_truthy()? {
            return Ok(false);
        }
        if source.eq(0_f64)? {
            return Ok(true);
        }
        let absolute = source
            .py()
            .import("operator")?
            .call_method1("abs", (source,))?;
        return array_absolute_decade(&absolute);
    }
    if source.cast::<numpy::PyUntypedArray>().is_ok() {
        let stage = super::logit_array::single_decade(source)?;
        let events: Vec<_> = stage
            .diagnostics
            .into_iter()
            .map(|event| {
                (
                    event.operation,
                    event.flags.bits(),
                    event.ignored_flags.bits(),
                )
            })
            .collect();
        if !events.is_empty() {
            source
                .py()
                .import("matplotlib_gx.frontend.numeric_diagnostics")?
                .call_method1("publish", (events,))?;
        }
        return stage.result.map_err(super::error);
    }
    let (real, imaginary, _, _) = scalar(source)?;
    if !real.is_finite() || !imaginary.is_finite() {
        return Ok(false);
    }
    if source.eq(0_f64)? {
        return Ok(true);
    }
    let absolute = source
        .py()
        .import("operator")?
        .call_method1("abs", (source,))?;
    if absolute.cast::<numpy::PyUntypedArray>().is_ok() || ufunc::overridden(&absolute)? {
        return array_absolute_decade(&absolute);
    }
    let (absolute, _, precision, _) = scalar(&absolute)?;
    let stage = logit_array::absolute_decade(absolute, precision);
    let diagnostics: Vec<_> = stage
        .diagnostics
        .into_iter()
        .map(|event| {
            (
                event.operation,
                event.flags.bits(),
                event.ignored_flags.bits(),
            )
        })
        .collect();
    if !diagnostics.is_empty() {
        source
            .py()
            .import("matplotlib_gx.frontend.numeric_diagnostics")?
            .call_method1("publish", (diagnostics,))?;
    }
    stage.result.map_err(super::error)
}

fn array_absolute_decade(absolute: &Bound<'_, PyAny>) -> PyResult<bool> {
    let logarithm = ufunc::unary("log", absolute)?;
    let divisor = absolute
        .py()
        .import("numpy")?
        .call_method1("float64", (std::f64::consts::LN_10,))?;
    let logarithm = ufunc::binary("divide", &logarithm, &divisor)?;
    let rounded = ufunc::unary("rint", &logarithm)?;
    ufunc::close(&logarithm, &rounded)
}

fn integer_round(raw: f64, kind: &str) -> PyResult<f64> {
    if raw.is_nan() {
        return Err(PyValueError::new_err(format!(
            "cannot convert {kind} NaN to integer"
        )));
    }
    if raw.is_infinite() {
        return Err(PyOverflowError::new_err(format!(
            "cannot convert {kind} infinity to integer"
        )));
    }
    Ok(raw.round_ties_even())
}

pub(super) fn ideal(source: &Bound<'_, PyAny>) -> PyResult<bool> {
    if decade(source)? {
        return Ok(true);
    }
    let py = source.py();
    let operator = py.import("operator")?;
    let complement = operator.call_method1("sub", (1_i32, source))?;
    if decade(&complement)? {
        return Ok(true);
    }
    let doubled = operator.call_method1("mul", (2_i32, source))?;
    // Class identity does not invoke a user object's dtype property merely to
    // decide whether round belongs to its explicit extension protocol.
    let numpy = py.import("numpy")?;
    let mut builtin_numpy_float = false;
    for name in [
        "float16",
        "float32",
        "float64",
        "longdouble",
        "int8",
        "int16",
        "int32",
        "int64",
        "uint8",
        "uint16",
        "uint32",
        "uint64",
    ] {
        builtin_numpy_float |= doubled.get_type().is(numpy.getattr(name)?);
    }
    // The source calls round before math.isclose converts its first operand.
    let (rounded, rounded_object) =
        if doubled.get_type().is(py.get_type::<PyFloat>()) || builtin_numpy_float {
            (
                Some(integer_round(
                    doubled.extract()?,
                    if doubled.get_type().is(numpy.getattr("longdouble")?) {
                        "longdouble"
                    } else {
                        "float"
                    },
                )?),
                None,
            )
        } else if doubled.get_type().is(py.get_type::<PyComplex>()) {
            return Err(PyTypeError::new_err(
                "type complex doesn't define __round__ method",
            ));
        } else {
            (
                None,
                Some(py.import("builtins")?.call_method1("round", (&doubled,))?),
            )
        };
    let raw: f64 = doubled.extract()?;
    let rounded = match (rounded, rounded_object) {
        (Some(value), _) => value,
        (_, Some(value)) => value.extract()?,
        _ => return Err(value("missing explicit round result")),
    };
    let close = raw == rounded
        || (raw.is_finite()
            && rounded.is_finite()
            && ((raw - rounded).abs() <= 1e-9 * raw.abs()
                || (raw - rounded).abs() <= 1e-9 * rounded.abs()));
    if !close {
        return Ok(false);
    }
    let second = operator.call_method1("mul", (2_i32, source))?;
    let (real, _, _, complex) = scalar(&second)?;
    if complex {
        let category = py.import("numpy.exceptions")?.getattr("ComplexWarning")?;
        py.import("warnings")?.call_method1(
            "warn",
            (
                "Casting complex values to real discards the imaginary part",
                category,
            ),
        )?;
    }
    let long = second
        .get_type()
        .is_subclass(numpy.getattr("longdouble")?.cast::<pyo3::types::PyType>()?)?
        || second.get_type().is_subclass(
            numpy
                .getattr("clongdouble")?
                .cast::<pyo3::types::PyType>()?,
        )?;
    Ok(integer_round(real, if long { "longdouble" } else { "float" })? == 1.)
}
