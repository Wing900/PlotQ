//! Immutable calendar inputs; queries own no Figure, cache or host datetime.
use crate::protocol::{required, value};
use matplotlib_gx_core::solve::{
    date::{self, *},
    range::calendar::epoch_unix_microseconds,
};
use pyo3::{
    exceptions::{PyAttributeError, PyOverflowError, PyValueError},
    prelude::*,
    types::{PyDict, PyString},
};

use crate::date_locale_protocol::{NativeDateLocale, Resource};
use matplotlib_gx_python_text::{code_points, from_code_points};
use std::sync::Arc;

fn rule(d: &Bound<'_, PyDict>) -> PyResult<TransitionRule> {
    let kind: String = required(d, "kind")?.extract()?;
    let day = match kind.as_str() {
        "month_weekday" => RuleDay::MonthWeekday {
            month: required(d, "month")?.extract()?,
            week: required(d, "week")?.extract()?,
            weekday: required(d, "weekday")?.extract()?,
        },
        "day" => RuleDay::Day {
            number: required(d, "number")?.extract()?,
            julian: required(d, "julian")?.extract()?,
        },
        _ => return Err(value("unknown timezone rule declaration")),
    };
    Ok(TransitionRule {
        day,
        at_seconds: required(d, "at_seconds")?.extract()?,
    })
}
fn zone(d: &Bound<'_, PyDict>) -> PyResult<(ZoneTable, Vec<Vec<u32>>)> {
    let offsets: Vec<(i64, i64, Bound<'_, PyString>)> = required(d, "offsets")?.extract()?;
    let names = offsets
        .iter()
        .map(|(_, _, name)| code_points(name))
        .collect::<PyResult<Vec<_>>>()?;
    let transitions: Vec<(i64, usize)> = required(d, "transitions")?.extract()?;
    let tail = required(d, "tail")?.cast_into::<PyDict>()?;
    let kind: String = required(&tail, "kind")?.extract()?;
    let tail = match kind.as_str() {
        "fixed" => ZoneTail::Offset(required(&tail, "offset")?.extract()?),
        "annual" => ZoneTail::Annual(AnnualRules {
            standard: required(&tail, "standard")?.extract()?,
            daylight: required(&tail, "daylight")?.extract()?,
            start: rule(&required(&tail, "start")?.cast_into::<PyDict>()?)?,
            end: rule(&required(&tail, "end")?.cast_into::<PyDict>()?)?,
        }),
        _ => return Err(value("unknown timezone tail declaration")),
    };
    let first_local = required(d, "first_local")?.extract()?;
    ZoneTable::new(
        offsets
            .into_iter()
            .map(|(microseconds, daylight_microseconds, _name)| ZoneOffset {
                microseconds,
                daylight_microseconds,
            })
            .collect(),
        required(d, "before")?.extract()?,
        transitions
            .into_iter()
            .map(|(unix_seconds, offset)| ZoneTransition {
                unix_seconds,
                offset,
            })
            .collect(),
        tail,
    )
    .and_then(|zone| zone.with_first_local_offset(first_local))
    .map(|zone| (zone, names))
    .map_err(|e| value(format!("invalid timezone declaration: {e:?}")))
}
fn names<const N: usize>(d: &Bound<'_, PyDict>, key: &str) -> PyResult<[String; N]> {
    required(d, key)?
        .extract::<Vec<String>>()?
        .try_into()
        .map_err(|_| value(format!("date locale {key} requires {N} entries")))
}
fn locale(d: &Bound<'_, PyDict>) -> PyResult<date::format::DateLocale> {
    Ok(date::format::DateLocale {
        abbreviated_weekdays: names(d, "abbreviated_weekdays")?,
        weekdays: names(d, "weekdays")?,
        abbreviated_months: names(d, "abbreviated_months")?,
        months: names(d, "months")?,
        periods: names(d, "periods")?,
        date: required(d, "date")?.extract()?,
        time: required(d, "time")?.extract()?,
        date_time: required(d, "date_time")?.extract()?,
        long_date: required(d, "long_date")?.extract()?,
        long_date_time: required(d, "long_date_time")?.extract()?,
    })
}

enum InputLocale {
    Legacy(Box<date::format::DateLocale>),
    Captured(Arc<Resource>),
}

/// Owned input resource reusable across direct and batched date queries.
#[pyclass(frozen, module = "matplotlib_gx._native")]
pub(crate) struct NativeDateInputs {
    zone: ZoneTable,
    zone_names: Vec<Vec<u32>>,
    locale: InputLocale,
    process_zones: [(Vec<u32>, Vec<u32>); 3],
    unknown_dst: bool,
}
#[pymethods]
impl NativeDateInputs {
    #[new]
    #[pyo3(signature=(zone_declaration, locale_declaration, process_zones, unknown_dst=false))]
    fn new(
        zone_declaration: &Bound<'_, PyDict>,
        locale_declaration: &Bound<'_, PyAny>,
        process_zones: Vec<(Bound<'_, PyString>, Bound<'_, PyString>)>,
        unknown_dst: bool,
    ) -> PyResult<Self> {
        let (zone, zone_names) = zone(zone_declaration)?;
        Ok(Self {
            zone,
            zone_names,
            locale: if let Ok(resource) =
                locale_declaration.extract::<PyRef<'_, NativeDateLocale>>()
            {
                InputLocale::Captured(Arc::clone(&resource.resource))
            } else {
                InputLocale::Legacy(Box::new(locale(locale_declaration.cast::<PyDict>()?)?))
            },
            process_zones: process_zones
                .into_iter()
                .map(|(offset, name)| Ok((code_points(&offset)?, code_points(&name)?)))
                .collect::<PyResult<Vec<_>>>()?
                .try_into()
                .map_err(|_| value("three process timezone states are required"))?,
            unknown_dst,
        })
    }
    #[pyo3(signature=(ordinal, epoch, pattern, usetex=false))]
    fn format<'py>(
        &self,
        py: Python<'py>,
        ordinal: f64,
        epoch: &str,
        pattern: &Bound<'py, PyString>,
        usetex: bool,
    ) -> PyResult<Bound<'py, PyString>> {
        self.format_one(py, ordinal, epoch, pattern, usetex)
    }
    #[pyo3(signature=(ordinals, epoch, pattern, usetex=false))]
    fn format_many<'py>(
        &self,
        py: Python<'py>,
        ordinals: Vec<f64>,
        epoch: &str,
        pattern: &Bound<'py, PyString>,
        usetex: bool,
    ) -> PyResult<Vec<Bound<'py, PyString>>> {
        ordinals
            .into_iter()
            .map(|ordinal| self.format_one(py, ordinal, epoch, pattern, usetex))
            .collect()
    }
}

impl NativeDateInputs {
    fn format_one<'py>(
        &self,
        py: Python<'py>,
        ordinal: f64,
        epoch: &str,
        pattern: &Bound<'py, PyString>,
        usetex: bool,
    ) -> PyResult<Bound<'py, PyString>> {
        if ordinal.is_nan() {
            return Err(PyValueError::new_err("cannot convert float NaN to integer"));
        }
        if ordinal.is_infinite() {
            return Err(PyOverflowError::new_err(
                "cannot convert float infinity to integer",
            ));
        }
        let origin = epoch_unix_microseconds(epoch).map_err(value)?;
        let timestamp = numpy_ordinal_timestamp(ordinal, origin)
            .map_err(|error| match error {
                DateError::NonFinite => {
                    PyOverflowError::new_err("cannot convert float infinity to integer")
                }
                DateError::Overflow => PyOverflowError::new_err("int too big to convert"),
                DateError::TimestampOverflow => {
                    PyOverflowError::new_err("Overflow in datetime64 + timedelta64 addition")
                }
                _ => value(format!("invalid ordinal declaration: {error:?}")),
            })?
            .ok_or_else(|| {
                PyAttributeError::new_err("'NoneType' object has no attribute 'replace'")
            })?;
        let local = zoned_timestamp(i128::from(timestamp), ordinal.abs() > 70. * 365., &self.zone)
            .map_err(|error| {
                if error == DateError::CalendarRange && utc_timestamp_parts(timestamp).is_err() {
                    let ordinal = matplotlib_gx_core::numeric::float_string::float_repr(ordinal);
                    let date = iso_microseconds(timestamp);
                    value(format!("Date ordinal {ordinal} converts to {date} (using epoch {epoch}), but Matplotlib dates must be between year 0001 and 9999."))
                } else if error == DateError::CalendarRange {
                    PyOverflowError::new_err("date value out of range")
                } else {
                    value(format!("invalid ordinal declaration: {error:?}"))
                }
            })?;
        let offset = &self.zone.offsets()[local.offset];
        let process = if self.unknown_dst {
            0
        } else if offset.daylight_microseconds == 0 {
            1
        } else {
            2
        };
        let output = match &self.locale {
            InputLocale::Captured(resource) => resource.format(
                py,
                local.parts,
                &code_points(pattern)?,
                date::format::DateZone::<[u32]> {
                    microseconds: Some(offset.microseconds),
                    name: Some(&self.zone_names[local.offset]),
                    process_offset: &self.process_zones[process].0,
                    process_name: &self.process_zones[process].1,
                },
                usetex,
            )?,
            InputLocale::Legacy(locale) => {
                let process_offset = from_code_points(py, &self.process_zones[process].0)?;
                let process_name = from_code_points(py, &self.process_zones[process].1)?;
                let name = from_code_points(py, &self.zone_names[local.offset])?;
                let zone = date::format::DateZone {
                    microseconds: Some(offset.microseconds),
                    name: Some(name.to_str()?),
                    process_offset: process_offset.to_str()?,
                    process_name: process_name.to_str()?,
                };
                let text =
                    date::format::format_windows(pattern.to_str()?, local.parts, zone, locale)
                        .map_err(value)?;
                let text = if usetex {
                    date::format::wrap_tex(&text)
                } else {
                    text
                };
                text.chars().map(u32::from).collect()
            }
        };
        from_code_points(py, &output)
    }
}
