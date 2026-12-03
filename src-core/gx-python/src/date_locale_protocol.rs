//! Owned locale resource; metadata compilation is separate from calendar queries.
use crate::protocol::{required, value};
use matplotlib_gx_core::solve::date::{
    DateParts,
    format::{
        self, DateLocale, DateZone,
        prepare::{self, Field, PrepareError},
    },
    locale::{LocaleProbe, compile_pattern},
};
use matplotlib_gx_locale_runtime::{Locale, LocaleError, encoding::Encoding};
use matplotlib_gx_python_text::{code_points, from_code_points};
use pyo3::{
    exceptions::PyUnicodeEncodeError,
    prelude::*,
    types::{PyDict, PyString},
};
use std::sync::Arc;

pub(crate) struct Resource {
    codec: Locale,
    encoding: Encoding,
    locale: DateLocale<Vec<u8>>,
}
fn unicode_error(
    py: Python<'_>,
    text: &[u32],
    encoding: &str,
    start: usize,
    end: usize,
    reason: &str,
) -> PyErr {
    let result = from_code_points(py, text).and_then(|text| {
        py.get_type::<PyUnicodeEncodeError>()
            .call1((encoding, text, start, end, reason))
    });
    match result {
        Ok(error) => PyErr::from_value(error.into_any()),
        Err(error) => error,
    }
}
fn encode(codec: &Locale, text: &[u32], py: Python<'_>) -> PyResult<Vec<u8>> {
    codec.encode(text, true).map_err(|error| match error {
        LocaleError::Encode(index) => {
            unicode_error(py, text, "locale", index, index + 1, "encoding error")
        }
        _ => value(error),
    })
}
fn names<const N: usize>(
    d: &Bound<'_, PyDict>,
    key: &str,
    codec: &Locale,
) -> PyResult<[Vec<u8>; N]> {
    let source = required(d, key)?.extract::<Vec<Bound<'_, PyString>>>()?;
    let values = source
        .into_iter()
        .map(|text| encode(codec, &code_points(&text)?, d.py()))
        .collect::<PyResult<Vec<_>>>()?;
    values
        .try_into()
        .map_err(|_| value(format!("date locale {key} requires {N} entries")))
}
fn parts(fields: &[u32]) -> PyResult<DateParts> {
    let [year, month, day, hour, minute, second, microsecond] = fields else {
        return Err(value("seven calendar fields are required"));
    };
    let part = DateParts {
        year: u16::try_from(*year).map_err(value)?,
        month: u8::try_from(*month).map_err(value)?,
        day: u8::try_from(*day).map_err(value)?,
        hour: u8::try_from(*hour).map_err(value)?,
        minute: u8::try_from(*minute).map_err(value)?,
        second: u8::try_from(*second).map_err(value)?,
        microsecond: *microsecond,
    };
    part.unix_microseconds()
        .map_err(|_| value("invalid date formatting declaration"))?;
    Ok(part)
}

/// Immutable byte locale, charset declarations and compiled calendar templates.
#[pyclass(frozen, module = "matplotlib_gx._native")]
pub(crate) struct NativeDateLocale {
    pub(crate) resource: Arc<Resource>,
}
#[pymethods]
impl NativeDateLocale {
    #[new]
    fn new(metadata: &Bound<'_, PyDict>, ctype: &str, time_code_page: u32) -> PyResult<Self> {
        let codec = Locale::new(ctype).map_err(value)?;
        let encoding = Encoding::new(time_code_page).map_err(value)?;
        let mut locale = DateLocale {
            abbreviated_weekdays: names(metadata, "abbreviated_weekdays", &codec)?,
            weekdays: names(metadata, "weekdays", &codec)?,
            abbreviated_months: names(metadata, "abbreviated_months", &codec)?,
            months: names(metadata, "months", &codec)?,
            periods: names(metadata, "periods", &codec)?,
            date: Vec::new(),
            time: Vec::new(),
            date_time: Vec::new(),
            long_date: Vec::new(),
            long_date_time: Vec::new(),
        };
        let fields = required(metadata, "probe_parts")?.extract::<Vec<Vec<u32>>>()?;
        let outputs =
            required(metadata, "probe_outputs")?.extract::<Vec<Vec<Bound<'_, PyString>>>>()?;
        if fields.len() != outputs.len() || outputs.iter().any(|row| row.len() != 5) {
            return Err(value(
                "five locale observations per fixed probe are required",
            ));
        }
        let fields = fields
            .iter()
            .map(|v| parts(v))
            .collect::<PyResult<Vec<_>>>()?;
        let outputs = outputs
            .iter()
            .map(|row| {
                row.iter()
                    .map(|text| encode(&codec, &code_points(text)?, metadata.py()))
                    .collect::<PyResult<Vec<_>>>()
            })
            .collect::<PyResult<Vec<_>>>()?;
        let mut templates = Vec::new();
        for column in 0..5 {
            let probes: Vec<_> = fields
                .iter()
                .zip(&outputs)
                .map(|(parts, row)| LocaleProbe {
                    parts: *parts,
                    output: &row[column],
                })
                .collect();
            templates.push(compile_pattern(&locale, &probes).map_err(value)?);
        }
        let [date, time, date_time, long_date, long_date_time]: [Vec<u8>; 5] = templates
            .try_into()
            .map_err(|_| value("invalid locale template count"))?;
        locale.date = date;
        locale.time = time;
        locale.date_time = date_time;
        locale.long_date = long_date;
        locale.long_date_time = long_date_time;
        Ok(Self {
            resource: Arc::new(Resource {
                codec,
                encoding,
                locale,
            }),
        })
    }
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature=(fields, pattern, utc_offset=None, zone_name=None, process_offset=None, process_name=None, usetex=false))]
    fn format<'py>(
        &self,
        py: Python<'py>,
        fields: Vec<u32>,
        pattern: &Bound<'py, PyString>,
        utc_offset: Option<i64>,
        zone_name: Option<&Bound<'py, PyString>>,
        process_offset: Option<&Bound<'py, PyString>>,
        process_name: Option<&Bound<'py, PyString>>,
        usetex: bool,
    ) -> PyResult<Bound<'py, PyString>> {
        let name = zone_name.map(code_points).transpose()?;
        let text = self.resource.format(
            py,
            parts(&fields)?,
            &code_points(pattern)?,
            DateZone::<[u32]> {
                microseconds: utc_offset,
                name: name.as_deref(),
                process_offset: &process_offset
                    .map(code_points)
                    .transpose()?
                    .unwrap_or_default(),
                process_name: &process_name
                    .map(code_points)
                    .transpose()?
                    .unwrap_or_default(),
            },
            usetex,
        )?;
        from_code_points(py, &text)
    }
}
impl Resource {
    pub(crate) fn format(
        &self,
        py: Python<'_>,
        parts: DateParts,
        pattern: &[u32],
        zone: DateZone<'_, [u32]>,
        usetex: bool,
    ) -> PyResult<Vec<u32>> {
        let prepared = prepare::pattern(pattern, parts.microsecond, zone.microseconds, zone.name)
            .map_err(|error| match error {
            PrepareError::Unicode { field, start, end } => {
                let escaped;
                let text = if field == Field::Pattern {
                    pattern
                } else {
                    escaped = zone
                        .name
                        .unwrap_or_default()
                        .iter()
                        .flat_map(|&c| std::iter::repeat_n(c, if c == 37 { 2 } else { 1 }))
                        .collect::<Vec<_>>();
                    &escaped
                };
                unicode_error(py, text, "utf-8", start, end, "surrogates not allowed")
            }
            _ => value("invalid date formatting declaration"),
        })?;
        let encoded = encode(&self.codec, &prepared, py)?;
        format::check_explicit_year(&encoded, parts.year, None).map_err(value)?;
        let Some(encoded) = self.encoding.canonical_bytes(&encoded).map_err(value)? else {
            return Ok(Vec::new());
        };
        let process_offset = encode(&self.codec, zone.process_offset, py)?;
        let process_name = encode(&self.codec, zone.process_name, py)?;
        let zone = DateZone::<[u8]> {
            microseconds: None,
            name: None,
            process_offset: &process_offset,
            process_name: &process_name,
        };
        let output =
            format::format_windows_bytes(&encoded, parts, zone, &self.locale).map_err(value)?;
        let Some(output) = self.encoding.canonical_bytes(&output).map_err(value)? else {
            return Ok(Vec::new());
        };
        let output = self.codec.decode(&output).map_err(value)?;
        Ok(if usetex {
            format::wrap_tex_codepoints(&output)
        } else {
            output
        })
    }
}
