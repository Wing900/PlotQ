//! Pure autoscale stages around explicit user callbacks; no cached result state.
mod array;
use crate::protocol::{required, value};
use matplotlib_gx_core::numeric::Precision;
use matplotlib_gx_core::solve::{axis::BasicLocator, range::stages::*};
use pyo3::{prelude::*, types::PyDict};

fn precision(name: &str) -> PyResult<Precision> {
    match name {
        "float16" => Ok(Precision::F16),
        "float32" => Ok(Precision::F32),
        "float64" => Ok(Precision::F64),
        _ => Err(value("unsupported margin precision")),
    }
}
fn name(value: Precision) -> &'static str {
    match value {
        Precision::F16 => "float16",
        Precision::F32 => "float32",
        Precision::F64 => "float64",
    }
}

fn diagnostics(
    output: &Bound<'_, PyDict>,
    events: &[matplotlib_gx_core::numeric::diagnostics::OperationEvent],
) -> PyResult<()> {
    let events = events
        .iter()
        .filter(|event| event.flags.bits() != 0)
        .map(|event| {
            (
                event.operation,
                event.flags.bits(),
                event.ignored_flags.bits(),
            )
        })
        .collect::<Vec<_>>();
    output.set_item("diagnostics", events)
}

fn integer_precision(
    name: &str,
) -> Option<matplotlib_gx_core::solve::range::margin_integer::IntegerPrecision> {
    use matplotlib_gx_core::solve::range::margin_integer::IntegerPrecision;
    let (signed, suffix) = if let Some(bits) = name.strip_prefix("uint") {
        (false, bits)
    } else {
        (true, name.strip_prefix("int")?)
    };
    let bits = suffix.parse().ok()?;
    IntegerPrecision::new(bits, signed)
}

pub(crate) fn query<'py>(py: Python<'py>, d: &Bound<'py, PyDict>) -> PyResult<Bound<'py, PyDict>> {
    let operation: String = required(d, "operation")?.extract()?;
    let output = PyDict::new(py);
    let limits = || required(d, "limits")?.extract::<[f64; 2]>();
    match operation.as_str() {
        "summary" => {
            let intervals: Vec<[f64; 2]> = required(d, "intervals")?.extract()?;
            let result = shared_limits(&intervals, required(d, "explicit")?.extract()?);
            output.set_item("limits", result)?;
        }
        "minimum" => {
            let values: Vec<f64> = required(d, "values")?.extract()?;
            output.set_item("value", shared_minimum(&values))?;
        }
        "sticky" => {
            let values: Vec<f64> = required(d, "values")?.extract()?;
            output.set_item(
                "bounds",
                sticky_bounds(limits()?, &values, required(d, "positive_only")?.extract()?),
            )?;
        }
        "limit" => {
            let scale =
                crate::scale_protocol::scale(&required(d, "scale")?.cast_into::<PyDict>()?)?;
            let storage: String = d
                .get_item("minpos_precision")?
                .map(|v| v.extract())
                .transpose()?
                .unwrap_or_else(|| "float64".into());
            let result = scale.limit_range_typed(
                limits()?,
                required(d, "minpos")?.extract()?,
                precision(&storage)?,
            );
            output.set_item("limits", result.limits)?;
            output.set_item("replaced", result.replaced)?;
            output.set_item("minimum_defaulted", result.minimum_defaulted)?;
        }
        "margin_array" => return array::query(py, d),
        "margin_cast" => {
            let storage: String = required(d, "precision")?.extract()?;
            if let Some(integer) = integer_precision(&storage) {
                let scalar: i128 = required(d, "value")?.extract()?;
                if !integer.contains(scalar) {
                    return Err(pyo3::exceptions::PyOverflowError::new_err(format!(
                        "Python integer {scalar} out of bounds for {storage}"
                    )));
                }
                output.set_item("value", scalar)?;
                output.set_item("diagnostics", Vec::<(&str, u8, u8)>::new())?;
            } else {
                let result = matplotlib_gx_core::numeric::diagnostics::cast_float(
                    required(d, "value")?.extract()?,
                    precision(&storage)?,
                );
                output.set_item("value", result.value)?;
                output.set_item("diagnostics", [("cast", result.flags.bits(), 0_u8)])?;
            }
        }
        "margin_difference" => {
            let python_integer = d
                .get_item("python_integer_input")?
                .map(|v| v.extract::<bool>())
                .transpose()?
                .unwrap_or(false);
            if python_integer {
                let scalar = matplotlib_gx_core::solve::range::margin_integer::python_difference(
                    required(d, "limits")?.extract()?,
                )
                .ok_or_else(|| value("integer subtraction overflow"))?;
                output.set_item("value", scalar)?;
                output.set_item("diagnostics", Vec::<(&str, u8, u8)>::new())?;
                return Ok(output);
            }
            let input: String = required(d, "input_precision")?.extract()?;
            if let Some(integer) = integer_precision(&input) {
                let (value, flags) = integer.difference_status(required(d, "limits")?.extract()?);
                output.set_item("value", value)?;
                output.set_item("diagnostics", [("scalar subtract", flags.bits(), 0_u8)])?;
            } else {
                let pair = limits()?;
                let result = matplotlib_gx_core::numeric::diagnostics::binary(
                    matplotlib_gx_core::numeric::diagnostics::BinaryOperation::Subtract,
                    precision(&input)?,
                    pair[1],
                    pair[0],
                );
                output.set_item("value", result.value)?;
                output.set_item(
                    "diagnostics",
                    [("scalar subtract", result.flags.bits(), 0_u8)],
                )?;
            }
        }
        "margin" => {
            let input: String = required(d, "input_precision")?.extract()?;
            let arithmetic: String = required(d, "arithmetic_precision")?.extract()?;
            let zero_nonfinite = required(d, "zero_nonfinite")?.extract()?;
            let result = if let Some(integer) = integer_precision(&input) {
                let pair: [i128; 2] = required(d, "limits")?.extract()?;
                let python_input: bool = d
                    .get_item("python_integer_input")?
                    .map(|v| v.extract())
                    .transpose()?
                    .unwrap_or(false);
                if let Some(arithmetic_integer) = integer_precision(&arithmetic) {
                    let margin: i128 = required(d, "margin")?.extract()?;
                    let weak: bool = required(d, "weak_margin")?.extract()?;
                    if weak && !python_input && !arithmetic_integer.contains(margin) {
                        return Err(pyo3::exceptions::PyOverflowError::new_err(format!(
                            "Python integer {margin} out of bounds for {arithmetic}"
                        )));
                    }
                    use matplotlib_gx_core::solve::range::margin_integer::{
                        integer_margin_status, python_integer_margin,
                    };
                    if python_input && !weak {
                        let difference =
                            matplotlib_gx_core::solve::range::margin_integer::python_difference(
                                pair,
                            )
                            .ok_or_else(|| value("integer subtraction overflow"))?;
                        for operand in [difference, pair[0], pair[1]] {
                            if !arithmetic_integer.contains(operand) {
                                return Err(pyo3::exceptions::PyOverflowError::new_err(format!(
                                    "Python integer {operand} out of bounds for {arithmetic}"
                                )));
                            }
                        }
                    }
                    let expanded = if python_input && weak {
                        python_integer_margin(pair, margin)
                            .ok_or_else(|| value("integer margin overflow"))?
                    } else {
                        let computed =
                            integer_margin_status(pair, margin, integer, arithmetic_integer);
                        diagnostics(&output, &computed.diagnostics)?;
                        computed.limits
                    };
                    output.set_item("limits", expanded)?;
                    output.set_item(
                        "precision",
                        if python_input && weak {
                            "object"
                        } else {
                            &arithmetic
                        },
                    )?;
                    output.set_item("finite_delta", true)?;
                    return Ok(output);
                }
                let (difference, difference_flags) = if python_input {
                    (
                        matplotlib_gx_core::solve::range::margin_integer::python_difference(pair)
                            .ok_or_else(|| value("integer subtraction overflow"))?,
                        matplotlib_gx_core::numeric::diagnostics::ErrorFlags::NONE,
                    )
                } else {
                    integer.difference_status(pair)
                };
                let mut expanded = scaled_margin_difference(
                    pair.map(|v| v as f64),
                    difference as f64,
                    required(d, "margin")?.extract()?,
                    Precision::F64,
                    precision(&arithmetic)?,
                    zero_nonfinite,
                );
                expanded.diagnostics[0].flags = difference_flags;
                if zero_nonfinite && !expanded.finite_delta {
                    diagnostics(&output, &expanded.diagnostics)?;
                    output.set_item("limits", pair)?;
                    output.set_item("precision", if python_input { "object" } else { &input })?;
                    output.set_item("finite_delta", false)?;
                    return Ok(output);
                }
                expanded
            } else {
                scaled_margin_typed(
                    limits()?,
                    required(d, "margin")?.extract()?,
                    precision(&input)?,
                    precision(&arithmetic)?,
                    zero_nonfinite,
                )
            };
            diagnostics(&output, &result.diagnostics)?;
            output.set_item("limits", result.limits)?;
            output.set_item("precision", name(result.precision))?;
            output.set_item("finite_delta", result.finite_delta)?;
        }
        "transform_margin" => {
            let scale =
                crate::scale_protocol::scale(&required(d, "scale")?.cast_into::<PyDict>()?)?;
            let (result, margin) = matplotlib_gx_core::solve::range::body::transformed_margin(
                scale,
                limits()?,
                required(d, "margin")?.extract()?,
                required(d, "clip")?.extract()?,
                required(d, "skip_nonfinite")?.extract()?,
            )
            .map_err(value)?;
            diagnostics(&output, &margin.diagnostics)?;
            output.set_item("limits", result)?;
            output.set_item("finite_delta", margin.finite_delta)?;
        }
        "solve_body" => {
            let result = matplotlib_gx_core::solve::range::body::AutoscaleBody {
                limits: limits()?,
                scale: crate::scale_protocol::scale(&required(d, "scale")?.cast_into::<PyDict>()?)?,
                minimum_positive: required(d, "minpos")?.extract()?,
                margin: required(d, "margin")?.extract()?,
                clip: required(d, "clip")?.extract()?,
                sticky: required(d, "bounds")?.extract()?,
            }
            .solve()
            .map_err(value)?;
            diagnostics(&output, &result.diagnostics)?;
            output.set_item("limits", result.limits)?;
            output.set_item("replaced", result.sticky_replaced)?;
        }
        "clamp" => {
            let pair = limits()?;
            let bounds = required(d, "bounds")?.extract()?;
            output.set_item("limits", clamp_sticky(pair, bounds))?;
            output.set_item("replaced", sticky_choices(pair, bounds))?;
        }
        "view" => {
            let locator = required(d, "locator")?.cast_into::<PyDict>()?;
            let (view, warning) = crate::locator_protocol::view_limits(
                &locator,
                limits()?,
                required(d, "tick_space")?.extract()?,
            )?;
            output.set_item("limits", [view.min(), view.max()])?;
            output.set_item("warning", warning)?;
        }
        "radial_view" => {
            let mut pair = limits()?;
            if required(d, "zero_allowed")?.extract::<bool>()? && pair[1] > pair[0] && pair[0] > 0.
            {
                pair[0] = 0.;
            }
            let view = BasicLocator::Null
                .view_limits_raw(pair, false)
                .map_err(value)?;
            output.set_item("limits", [view.min(), view.max()])?;
        }
        _ => return Err(value("invalid autoscale operation")),
    }
    Ok(output)
}
