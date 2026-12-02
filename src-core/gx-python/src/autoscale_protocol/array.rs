//! One typed ndarray declaration, one native loop, one ordered status response.
use super::{integer_precision, name, precision};
use crate::protocol::{required, value};
use matplotlib_gx_core::numeric::{Precision, diagnostics::OperationEvent};
use matplotlib_gx_core::solve::range::{
    margin_integer::integer_margin_difference_status, stages::scaled_margin_difference,
};
use pyo3::{prelude::*, types::PyDict};

/// Keep the existing margin arithmetic stages on the shared typed transport.
fn visit(
    data: &Bound<'_, PyAny>,
    apply: impl FnMut(crate::numeric_array::Scalar) -> PyResult<()>,
) -> PyResult<(usize, usize)> {
    let declaration = crate::numeric_array::visit(data, apply)?;
    Ok((declaration.shape.iter().product(), declaration.shape.len()))
}
fn aggregate(total: &mut Vec<OperationEvent>, events: &[OperationEvent]) {
    if total.is_empty() {
        total.extend_from_slice(events);
    } else {
        for (acc, event) in total.iter_mut().zip(events) {
            acc.flags = acc.flags.union(event.flags);
        }
    }
}
pub(super) fn query<'py>(py: Python<'py>, d: &Bound<'py, PyDict>) -> PyResult<Bound<'py, PyDict>> {
    let input: String = required(d, "input_precision")?.extract()?;
    let arithmetic: String = required(d, "arithmetic_precision")?.extract()?;
    let integer_input = integer_precision(&input);
    let integer_arithmetic = integer_precision(&arithmetic);
    let pair_float: [f64; 2] = required(d, "limits")?.extract()?;
    let pair_integer = if integer_input.is_some() {
        Some(required(d, "limits")?.extract::<[i128; 2]>()?)
    } else {
        None
    };
    let difference_float: f64 = required(d, "difference")?.extract()?;
    let difference_integer = if integer_input.is_some() {
        Some(required(d, "difference")?.extract::<i128>()?)
    } else {
        None
    };
    let input_precision = if integer_input.is_some() {
        Precision::F64
    } else {
        precision(&input)?
    };
    let arithmetic_precision = if integer_arithmetic.is_some() {
        None
    } else {
        Some(precision(&arithmetic)?)
    };
    let zero_nonfinite: bool = required(d, "zero_nonfinite")?.extract()?;
    let mut events = Vec::new();
    let mut first_float = None;
    let mut first_integer = None;
    let mut first_precision = arithmetic.clone();
    let mut first_finite = true;
    let mut count = 0;
    let data = required(d, "margin")?;
    let (size, ndim) = visit(&data, |scalar| {
        if let (Some(pair), Some(difference), Some(arithmetic)) =
            (pair_integer, difference_integer, integer_arithmetic)
        {
            let result =
                integer_margin_difference_status(pair, scalar.integer()?, difference, arithmetic);
            aggregate(&mut events, &result.diagnostics);
            if count == 0 {
                first_integer = Some(result.limits);
            }
        } else {
            let arithmetic =
                arithmetic_precision.ok_or_else(|| value("invalid integer margin input"))?;
            let result = scaled_margin_difference(
                pair_float,
                difference_float,
                scalar.float(),
                input_precision,
                arithmetic,
                zero_nonfinite,
            );
            aggregate(&mut events, &result.diagnostics);
            if count == 0 {
                first_finite = result.finite_delta;
                if zero_nonfinite && !first_finite && pair_integer.is_some() {
                    first_integer = pair_integer;
                    first_precision = input.clone();
                } else {
                    first_float = Some(result.limits);
                    first_precision = name(result.precision).into();
                }
            }
        }
        count += 1;
        Ok(())
    })?;
    let delta_array = ndim > 0 && (!zero_nonfinite || first_finite);
    let mut published = Vec::new();
    for event in events {
        let multiply = event.operation == "scalar multiply";
        let endpoint = matches!(event.operation, "scalar subtract" | "scalar add");
        let operation = if multiply {
            "multiply"
        } else if delta_array && endpoint {
            event
                .operation
                .strip_prefix("scalar ")
                .unwrap_or(event.operation)
        } else {
            event.operation
        };
        let flags = if integer_arithmetic.is_some() && (multiply || (delta_array && endpoint)) {
            event.flags.bits() & !2
        } else {
            event.flags.bits()
        };
        if flags != 0 {
            published.push((operation, flags, event.ignored_flags.bits()));
        }
        if size != 1 && multiply {
            break;
        }
    }
    let output = PyDict::new(py);
    output.set_item("diagnostics", published)?;
    output.set_item("finite_delta", first_finite)?;
    output.set_item("delta_array", delta_array)?;
    output.set_item("precision", first_precision)?;
    if let Some(pair) = first_integer {
        output.set_item("limits", pair)?;
    } else {
        output.set_item("limits", first_float)?;
    }
    Ok(output)
}
