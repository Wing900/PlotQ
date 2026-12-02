//! Shared builtin locator declaration parsing for tick and range queries.
use crate::protocol::{required, value};
use matplotlib_gx_core::solve::axis::*;
use pyo3::{prelude::*, types::PyDict};
macro_rules! field {
    ($d:expr,$key:expr,$default:expr) => {
        match $d.get_item($key)? {
            Some(v) => v.extract()?,
            None => $default,
        }
    };
}
fn range(pair: (f64, f64)) -> PyResult<AxisRange> {
    AxisRange::new(pair.0, pair.1).map_err(value)
}
pub(crate) fn locate(
    d: &Bound<'_, PyDict>,
    view: AxisRange,
    data: AxisRange,
    space: usize,
    budget: TickBudget,
) -> PyResult<Vec<f64>> {
    let kind: String = required(d, "kind")?.extract()?;
    let locations: Vec<f64> = field!(d, "locations", Vec::new());
    let subs: Vec<f64> = field!(d, "subs", vec![1.0]);
    let basic = match kind.as_str() {
        "null" => Some(BasicLocator::Null),
        "fixed" => Some(BasicLocator::Fixed {
            locations: &locations,
            bins: field!(d, "bins", None::<usize>),
        }),
        "multiple" => Some(BasicLocator::Multiple {
            base: field!(d, "base", 1.0),
            offset: field!(d, "offset", 0.0),
        }),
        "index" => Some(BasicLocator::Index {
            base: field!(d, "base", 1.0),
            offset: field!(d, "offset", 0.0),
        }),
        "auto_minor" => Some(BasicLocator::AutoMinor {
            divisions: field!(d, "divisions", None::<usize>),
            major: &locations,
            logarithmic: field!(d, "logarithmic", false),
        }),
        _ => None,
    };
    if let Some(locator) = basic {
        return locator.tick_values(view, data, budget).map_err(value);
    }
    let round_numbers: bool = field!(d, "round_numbers", false);
    match kind.as_str() {
        "linear" => {
            let raw: Vec<((f64, f64), Vec<f64>)> = field!(d, "presets", Vec::new());
            let presets = raw
                .iter()
                .map(|(limits, values)| Ok((range(*limits)?, values.as_slice())))
                .collect::<PyResult<Vec<_>>>()?;
            BasicLocator::Linear {
                count: field!(d, "count", 11),
                presets: &presets,
            }
            .tick_values(view, data, budget)
            .map_err(value)
        }
        "auto" | "max_n" => {
            let locator = max_n(d, space, budget)?;
            locator
                .tick_values_with_rounding(view, round_numbers)
                .map_err(value)
        }
        "log" => {
            let mode: String = field!(d, "subs_mode", String::new());
            let subs = match mode.as_str() {
                "" => LogSubs::Values(subs),
                "auto" => LogSubs::Auto,
                "all" => LogSubs::All,
                _ => return Err(value("invalid log subs mode")),
            };
            let mut locator = LogLocator::new(field!(d, "base", 10.0), subs).map_err(value)?;
            locator
                .set_numticks(field!(d, "numticks", None))
                .map_err(value)?;
            locator.set_tick_space(Some(space));
            locator.set_classic(field!(d, "classic", false));
            locator.set_budget(budget);
            locator
                .tick_values(view, field!(d, "minpos", None))
                .map_err(value)
        }
        "symlog" => SymmetricalLogLocator {
            base: field!(d, "base", 10.0),
            linear_threshold: field!(d, "threshold", 2.0),
            subs: &subs,
            numticks: field!(d, "numticks", 15),
        }
        .tick_values(view, budget)
        .map_err(value),
        "asinh" => {
            let subs: Vec<f64> = field!(d, "subs", Vec::new());
            AsinhLocator {
                base: field!(d, "base", 10.0),
                linear_width: field!(d, "width", 1.0),
                numticks: field!(d, "numticks", 11),
                symmetry_threshold: field!(d, "symmetry_threshold", 0.2),
                subs: &subs,
            }
            .axis_ticks(view, budget)
            .map_err(value)
        }
        "logit" => LogitLocator {
            minor: field!(d, "minor", false),
            bins: field!(d, "bins", space.max(2)),
            minimum_positive: field!(d, "minpos", None),
        }
        .tick_values(view, budget)
        .map_err(value),
        _ => Err(value(format!(
            "unimplemented builtin locator declaration: {kind}"
        ))),
    }
}
pub(crate) fn max_n(
    d: &Bound<'_, PyDict>,
    space: usize,
    budget: TickBudget,
) -> PyResult<MaxNLocator> {
    let kind: String = required(d, "kind")?.extract()?;
    let minimum: usize = field!(d, "min_n_ticks", 2);
    let bins: Option<usize> = field!(d, "bins", if kind == "auto" { None } else { Some(10) });
    let bins = bins.unwrap_or(space.max(minimum.saturating_sub(1).max(1)).min(9));
    let steps: Option<Vec<f64>> = field!(d, "steps", None);
    let mut locator = if let Some(steps) = steps {
        MaxNLocator::with_steps(bins, &steps)
    } else if kind == "auto" {
        MaxNLocator::with_steps(bins, &[1.0, 2.0, 2.5, 5.0, 10.0])
    } else {
        MaxNLocator::new(bins)
    }
    .map_err(value)?;
    locator.set_min_n_ticks(minimum);
    locator.set_integer(field!(d, "integer", false));
    locator.set_symmetric(field!(d, "symmetric", false));
    locator.set_legacy_3d(field!(d, "legacy_3d", false));
    locator.set_budget(budget);
    let prune: String = field!(d, "prune", String::new());
    locator.set_prune(match prune.as_str() {
        "" => Prune::None,
        "lower" => Prune::Lower,
        "upper" => Prune::Upper,
        "both" => Prune::Both,
        _ => return Err(value("invalid prune declaration")),
    });
    Ok(locator)
}

/// The same locator declarations also drive standard autoscale view expansion.
pub(crate) fn view_limits(
    d: &Bound<'_, PyDict>,
    limits: [f64; 2],
    space: usize,
) -> PyResult<(AxisRange, bool)> {
    let kind: String = required(d, "kind")?.extract()?;
    let rounding: bool = field!(d, "round_numbers", false);
    let mut warning = false;
    let view = match kind.as_str() {
        "default" => BasicLocator::Null.view_limits_raw(limits, rounding),
        "linear" => BasicLocator::Linear {
            count: field!(d, "count", 11),
            presets: &[],
        }
        .view_limits_raw(limits, rounding),
        "multiple" => BasicLocator::Multiple {
            base: field!(d, "base", 1.),
            offset: field!(d, "offset", 0.),
        }
        .view_limits_raw(limits, rounding),
        "max_n" | "auto" => {
            max_n(d, space, TickBudget::default())?.view_limits_raw(limits, rounding)
        }
        "log" => {
            let locator = LogLocator::new(field!(d, "base", 10.), LogSubs::Values(vec![1.]))
                .map_err(value)?;
            let minimum: Option<f64> = field!(d, "minpos", None);
            warning = locator.nonsingular(limits, minimum).map_err(value)?.2;
            locator.view_limits_raw(limits, minimum, rounding)
        }
        "symlog" => SymmetricalLogLocator {
            base: field!(d, "base", 10.),
            linear_threshold: 1.,
            subs: &[1.],
            numticks: 15,
        }
        .view_limits_raw(limits, rounding),
        _ => return Err(value("invalid locator view-limit policy")),
    }
    .map_err(value)?;
    Ok((view, warning))
}
