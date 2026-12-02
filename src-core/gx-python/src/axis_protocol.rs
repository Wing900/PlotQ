//! CPU axis declarations: dispatch only, all tick mathematics belongs to solve::axis.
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

pub(crate) fn query<'py>(
    py: Python<'py>,
    decl: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyDict>> {
    let view_pair: (f64, f64) = required(decl, "view")?.extract()?;
    let view = range(view_pair)?;
    let data = range(field!(decl, "data", view_pair))?;
    let budget = TickBudget {
        max_ticks: field!(decl, "max_ticks", None::<usize>),
    };
    let space: usize = field!(decl, "tick_space", 9);
    let locator = required(decl, "locator")?.cast_into::<PyDict>()?;
    let locations = locate(&locator, view, data, space, budget)?;
    let formatter = required(decl, "formatter")?.cast_into::<PyDict>()?;
    let (labels, offset) = format(&formatter, &locations, view, budget)?;
    let output = PyDict::new(py);
    output.set_item("locations", locations)?;
    output.set_item("labels", labels)?;
    output.set_item("offset", offset)?;
    Ok(output)
}
fn locate(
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
            let minimum: usize = field!(d, "min_n_ticks", 2);
            let bins: Option<usize> =
                field!(d, "bins", if kind == "auto" { None } else { Some(10) });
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
            locator.set_budget(budget);
            let prune: String = field!(d, "prune", String::new());
            locator.set_prune(match prune.as_str() {
                "" => Prune::None,
                "lower" => Prune::Lower,
                "upper" => Prune::Upper,
                "both" => Prune::Both,
                _ => return Err(value("invalid prune declaration")),
            });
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
fn format(
    d: &Bound<'_, PyDict>,
    locations: &[f64],
    view: AxisRange,
    budget: TickBudget,
) -> PyResult<(Vec<String>, String)> {
    let kind: String = required(d, "kind")?.extract()?;
    let offset: String = field!(d, "offset", String::new());
    let unicode: bool = field!(d, "unicode_minus", true);
    let labels = match kind.as_str() {
        "null" => PlainFormatter::Null
            .format(locations, view, budget)
            .map_err(value)?,
        "fixed" => {
            let labels: Vec<String> = required(d, "labels")?.extract()?;
            PlainFormatter::Fixed(&labels)
                .format(locations, view, budget)
                .map_err(value)?
        }
        "percent" => {
            let symbol: String = field!(d, "symbol", String::from("%"));
            PlainFormatter::Percent(PercentFormatter {
                maximum: field!(d, "maximum", 100.0),
                decimals: field!(d, "decimals", None),
                symbol: &symbol,
                unicode_minus: unicode,
                use_tex: field!(d, "use_tex", false),
                symbol_is_tex: field!(d, "symbol_is_tex", false),
            })
            .format(locations, view, budget)
            .map_err(value)?
        }
        "scalar" => {
            if field!(d, "use_locale", false)
                || field!(d, "math_text", false)
                || field!(d, "use_tex", false)
            {
                return Err(value(
                    "scalar locale/math declaration is not implemented yet",
                ));
            }
            let mut f = ScalarFormatter::new();
            let mode: String = field!(d, "offset_mode", String::from("auto"));
            f.set_use_offset(match mode.as_str() {
                "auto" => OffsetMode::Auto,
                "disabled" => OffsetMode::Disabled,
                "fixed" => OffsetMode::Fixed(required(d, "offset_value")?.extract()?),
                _ => return Err(value("invalid scalar offset mode")),
            })
            .map_err(value)?;
            f.set_scientific(field!(d, "scientific", true));
            f.set_power_limits(field!(d, "power_limits", (-5, 6)));
            f.set_offset_threshold(field!(d, "offset_threshold", 4));
            f.set_unicode_minus(unicode);
            let result = f.format(locations, view).map_err(value)?;
            return Ok((result.labels().to_vec(), result.offset().to_owned()));
        }
        "log" | "log_exponent" | "log_mathtext" | "log_scientific" => {
            let style = match kind.as_str() {
                "log" => LogLabelStyle::Plain,
                "log_exponent" => LogLabelStyle::Exponent,
                "log_mathtext" => LogLabelStyle::Mathtext,
                _ => LogLabelStyle::Scientific,
            };
            let mut f = LogFormatter::new(field!(d, "base", 10.0), style).map_err(value)?;
            f.set_unicode_minus(unicode);
            let policy = f.policy_mut();
            policy.set_budget(budget);
            policy.set_label_only_base(field!(d, "label_only_base", false));
            policy
                .set_linear_threshold(field!(d, "threshold", None))
                .map_err(value)?;
            policy
                .set_minor_thresholds(field!(d, "minor_thresholds", (1.0, 0.4)))
                .map_err(value)?;
            policy
                .set_min_exponent(field!(d, "min_exponent", 0.0))
                .map_err(value)?;
            f.format(locations, view).map_err(value)?
        }
        _ => {
            return Err(value(format!(
                "unimplemented builtin formatter declaration: {kind}"
            )));
        }
    };
    Ok((labels, offset))
}
