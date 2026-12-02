//! Pure autoscale stages around explicit user callbacks; no cached result state.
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
                        integer_margin, python_integer_margin,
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
                        integer_margin(pair, margin, integer, arithmetic_integer)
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
                let difference = if python_input {
                    matplotlib_gx_core::solve::range::margin_integer::python_difference(pair)
                        .ok_or_else(|| value("integer subtraction overflow"))?
                } else {
                    integer.difference(pair)
                };
                let expanded = scaled_margin_difference(
                    pair.map(|v| v as f64),
                    difference as f64,
                    required(d, "margin")?.extract()?,
                    Precision::F64,
                    precision(&arithmetic)?,
                    zero_nonfinite,
                );
                if zero_nonfinite && !expanded.finite_delta {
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
            output.set_item("limits", result.limits)?;
            output.set_item("precision", name(result.precision))?;
            output.set_item("finite_delta", result.finite_delta)?;
        }
        "transform_margin" => {
            let scale =
                crate::scale_protocol::scale(&required(d, "scale")?.cast_into::<PyDict>()?)?;
            let raw = limits()?;
            let clip: bool = required(d, "clip")?.extract()?;
            let transformed = [
                scale.forward_data(raw[0], clip).map_err(value)?,
                scale.forward_data(raw[1], clip).map_err(value)?,
            ];
            let margin = scaled_margin_typed(
                transformed,
                required(d, "margin")?.extract()?,
                Precision::F64,
                Precision::F64,
                true,
            );
            let skip: bool = required(d, "skip_nonfinite")?.extract()?;
            let result = if skip && !margin.finite_delta {
                raw
            } else {
                [
                    scale.inverse_data(margin.limits[0]).map_err(value)?,
                    scale.inverse_data(margin.limits[1]).map_err(value)?,
                ]
            };
            output.set_item("limits", result)?;
            output.set_item("finite_delta", margin.finite_delta)?;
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
