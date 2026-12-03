//! Direct locator entry preparation; preserve ignored/raw endpoint contracts.
use crate::protocol::{required, value};
use matplotlib_gx_core::solve::axis::{AxisError, AxisRange, TickBudget, nonsingular_interval};
use pyo3::{prelude::*, types::PyDict};

pub(crate) fn fixed_complex<'py>(d: &Bound<'py, PyDict>) -> PyResult<Bound<'py, PyDict>> {
    use matplotlib_gx_core::{numeric::Precision, solve::axis::fixed_complex_selection};
    let source = required(d, "locations")?;
    let mut locations = Vec::new();
    let storage = crate::numeric_array::visit_complex(&source, |entry| {
        locations.push([
            entry.real.arithmetic_float(),
            entry.imaginary.arithmetic_float(),
        ]);
        Ok(())
    })?;
    if storage.shape.len() != 1 {
        return Err(value("fixed locations must be one-dimensional"));
    }
    let precision = if storage.bytes == 8 {
        Precision::F32
    } else {
        Precision::F64
    };
    let selected = fixed_complex_selection(
        &locations,
        precision,
        required(d, "bins")?.extract()?,
        TickBudget::default(),
    )
    .map_err(value)?;
    let output = PyDict::new(d.py());
    output.set_item("fixed_slice", selected)?;
    Ok(output)
}

pub(crate) fn prepare<'py>(d: &Bound<'py, PyDict>) -> PyResult<Bound<'py, PyDict>> {
    let (mut low, mut high): (f64, f64) = required(d, "view")?.extract()?;
    let kind: String = required(d, "kind")?.extract()?;
    let symmetric: bool = d
        .get_item("symmetric")?
        .map(|v| v.extract())
        .transpose()?
        .unwrap_or(false);
    if kind == "max_n" && symmetric {
        let magnitude = if high.abs() > low.abs() {
            high.abs()
        } else {
            low.abs()
        };
        low = -magnitude;
        high = magnitude;
    }
    let (expander, tiny) = match kind.as_str() {
        "linear" => (0.05, 1e-15),
        "max_n" => (1e-13, 1e-14),
        _ => return Err(value("unknown locator interval policy")),
    };
    let view = nonsingular_interval(low, high, expander, tiny).map_err(value)?;
    let output = PyDict::new(d.py());
    output.set_item("view", view)?;
    Ok(output)
}

pub(crate) fn raw<'py>(d: &Bound<'py, PyDict>) -> PyResult<Bound<'py, PyDict>> {
    let (low, high): (f64, f64) = required(d, "view")?.extract()?;
    let locator = required(d, "locator")?.cast_into::<PyDict>()?;
    let space: usize = required(d, "tick_space")?.extract()?;
    let rounding = required(d, "round_numbers")?.extract()?;
    let solver = crate::locator_protocol::max_n(&locator, space, TickBudget::default())?;
    let values = solver
        .raw_tick_values(AxisRange::new(low, high).map_err(raw_error)?, rounding)
        .map_err(raw_error)?;
    let output = PyDict::new(d.py());
    output.set_item("locations", values)?;
    Ok(output)
}

pub(crate) fn linear<'py>(d: &Bound<'py, PyDict>) -> PyResult<Bound<'py, PyDict>> {
    let (low, high): (f64, f64) = required(d, "view")?.extract()?;
    let count: i128 = required(d, "count")?.extract()?;
    if count < 0 {
        return Err(value(format!(
            "Number of samples, {count}, must be non-negative."
        )));
    }
    let count = usize::try_from(count).map_err(|_| value("Maximum allowed size exceeded"))?;
    let samples = matplotlib_gx_core::numeric::linspace::linspace_f64(low, high, count)
        .map_err(|_| pyo3::exceptions::PyMemoryError::new_err("cannot allocate tick samples"))?;
    let output = PyDict::new(d.py());
    output.set_item("locations", samples.values)?;
    output.set_item(
        "diagnostics",
        samples
            .diagnostics
            .into_iter()
            .map(|event| {
                (
                    event.operation,
                    event.flags.bits(),
                    event.ignored_flags.bits(),
                )
            })
            .collect::<Vec<_>>(),
    )?;
    Ok(output)
}

fn raw_error(error: AxisError) -> PyErr {
    match error {
        AxisError::NonFiniteSpan
        | AxisError::NumericLimit {
            operation: "direct locator arange",
        } => value("arange: cannot compute length"),
        _ => value(error),
    }
}
