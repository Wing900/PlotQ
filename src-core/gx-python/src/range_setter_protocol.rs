//! Pure range-setter stages. Python retains unit/user callbacks and publication.
use crate::protocol::{required, value};
use matplotlib_gx_core::solve::range::setter::{
    ExpansionWarning, LocatorExpansion, limit_and_direct,
};
use pyo3::{prelude::*, types::PyDict};

pub(crate) fn query<'py>(py: Python<'py>, d: &Bound<'py, PyDict>) -> PyResult<Bound<'py, PyDict>> {
    let limits: [f64; 2] = required(d, "limits")?.extract()?;
    let operation: String = required(d, "operation")?.extract()?;
    let output = PyDict::new(py);
    match operation.as_str() {
        "expand" => {
            let locator = required(d, "locator")?.cast_into::<PyDict>()?;
            let kind: String = required(&locator, "kind")?.extract()?;
            if kind == "constant" {
                output.set_item("limits", required(&locator, "limits")?)?;
                output.set_item("warning", py.None())?;
                return Ok(output);
            }
            let policy = match kind.as_str() {
                "log" => LocatorExpansion::Log {
                    base: required(&locator, "base")?.extract()?,
                    minimum_positive: {
                        let values: Vec<f64> = required(&locator, "shared_minpos")?.extract()?;
                        values
                            .into_iter()
                            .reduce(|current, next| if next < current { next } else { current })
                    },
                },
                "logit" => LocatorExpansion::Logit {
                    minimum_positive: required(&locator, "minpos")?.extract()?,
                },
                "date" | "auto_date" => {
                    use matplotlib_gx_core::solve::range::calendar::{
                        frequency_days, unix_origin_days,
                    };
                    let unix_origin = if limits.into_iter().all(f64::is_finite) {
                        0.
                    } else {
                        let epoch: String = required(&locator, "epoch")?.extract()?;
                        unix_origin_days(&epoch).map_err(value)?
                    };
                    if kind == "auto_date" {
                        LocatorExpansion::AutoDate { unix_origin }
                    } else {
                        let unit_days = if let Some(unit) = locator.get_item("user_unit_days")? {
                            unit.extract()?
                        } else {
                            frequency_days(required(&locator, "frequency")?.extract()?)
                        };
                        LocatorExpansion::Date {
                            unit_days,
                            interval: required(&locator, "interval")?.extract()?,
                            unix_origin,
                        }
                    }
                }
                "default" => LocatorExpansion::Default,
                _ => return Err(value("invalid locator range expansion declaration")),
            };
            let result = policy.expand(limits).map_err(value)?;
            output.set_item("limits", result.limits)?;
            output.set_item(
                "warning",
                match result.warning {
                    None => None,
                    Some(ExpansionWarning::NoPositiveData) => Some("positive"),
                    Some(ExpansionWarning::NoProbabilityData) => Some("probability"),
                },
            )?;
        }
        "finalize" => {
            let scale =
                crate::scale_protocol::scale(&required(d, "scale")?.cast_into::<PyDict>()?)?;
            output.set_item(
                "limits",
                limit_and_direct(
                    scale,
                    limits,
                    required(d, "minpos")?.extract()?,
                    required(d, "reversed")?.extract()?,
                ),
            )?;
        }
        _ => return Err(value("invalid range setter operation")),
    }
    Ok(output)
}
