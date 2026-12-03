//! Calendar formatting from immutable locale and timezone declarations.
use super::{DateParts, civil_parts};
use crate::solve::range::calendar::civil_days;
use std::cell::Cell;

pub mod prepare;

/// Calendar names and expansion patterns, captured when locale inputs change.
#[derive(Clone, Debug)]
pub struct DateLocale<T = String> {
    /// Monday-first abbreviated weekday names.
    pub abbreviated_weekdays: [T; 7],
    /// Monday-first weekday names.
    pub weekdays: [T; 7],
    /// January-first abbreviated month names.
    pub abbreviated_months: [T; 12],
    /// January-first month names.
    pub months: [T; 12],
    /// Before-noon and after-noon names.
    pub periods: [T; 2],
    /// Short date pattern, expanded without Python's explicit-year precheck.
    pub date: T,
    /// Time pattern.
    pub time: T,
    /// Combined date/time pattern.
    pub date_time: T,
    /// Long date pattern selected by Windows `%#x`.
    pub long_date: T,
    /// Long combined pattern selected by Windows `%#c`.
    pub long_date_time: T,
}

/// Timezone strings after the host has declared the selected offset policy.
#[derive(Debug)]
pub struct DateZone<'a, T: ?Sized = str> {
    /// Aware datetime UTC offset; absent for a naive datetime.
    pub microseconds: Option<i64>,
    /// Aware datetime name; absent for a naive datetime.
    pub name: Option<&'a T>,
    /// Process timezone offset used by CRT directives with E/O/# modifiers.
    pub process_offset: &'a T,
    /// Process timezone name used by CRT directives with E/O/# modifiers.
    pub process_name: &'a T,
}

impl<T: ?Sized> Copy for DateZone<'_, T> {}
impl<T: ?Sized> Clone for DateZone<'_, T> {
    fn clone(&self) -> Self {
        *self
    }
}

/// Recoverable datetime formatting failures; the bridge maps these to ValueError.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DateFormatError {
    /// Invalid directive, modifier or cyclic locale expansion.
    InvalidFormat,
    /// Windows Python rejects explicit `%y` for dates before 1900.
    EarlyYear,
    /// Invalid civil date, clock field or UTC offset declaration.
    InvalidDate,
}
impl std::fmt::Display for DateFormatError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::InvalidFormat => "Invalid format string",
            Self::EarlyYear => "format %y requires year >= 1900 on Windows",
            Self::InvalidDate => "invalid date formatting declaration",
        })
    }
}
impl std::error::Error for DateFormatError {}

/// Apply Matplotlib's date-label TeX wrapper with ASCII word boundaries.
pub fn wrap_tex(text: &str) -> String {
    wrap_units(text.chars(), |c| c as u32, char::from)
        .into_iter()
        .collect()
}

/// Apply the same date-label wrapper while retaining lone surrogate code points.
pub fn wrap_tex_codepoints(text: &[u32]) -> Vec<u32> {
    wrap_units(text.iter().copied(), |c| c, u32::from)
}
fn wrap_units<T: Copy + PartialEq>(
    input: impl IntoIterator<Item = T>,
    code: impl Fn(T) -> u32,
    ascii: impl Fn(u8) -> T,
) -> Vec<T> {
    let mut output = Vec::new();
    let mut word = false;
    let append = |output: &mut Vec<T>, bytes: &[u8]| output.extend(bytes.iter().map(|&b| ascii(b)));
    append(&mut output, b"$\\mathdefault{");
    for unit in input {
        let c = code(unit);
        let next_word = (65..=90).contains(&c) || (97..=122).contains(&c);
        if next_word != word {
            append(&mut output, if word { b"$\\mathdefault{" } else { b"}$" });
            word = next_word;
        }
        match c {
            45 => append(&mut output, b"{-}"),
            58 => append(&mut output, b"{:}"),
            32 => append(&mut output, b"\\;"),
            _ => output.push(unit),
        }
    }
    if word {
        append(&mut output, b"$\\mathdefault{");
    }
    append(&mut output, b"}$");
    // Preserve source non-overlapping replace, including literal text that
    // forms an empty wrapper across a generated/literal boundary.
    let empty: Vec<T> = b"$\\mathdefault{}$".iter().map(|&b| ascii(b)).collect();
    let mut result = Vec::new();
    let mut index = 0;
    while index < output.len() {
        if output[index..].starts_with(&empty) {
            index += empty.len();
        } else {
            result.push(output[index]);
            index += 1;
        }
    }
    result
}

/// Format a Windows CPython datetime product without consulting process state.
/// Locale/timezone resources belong to the caller's input authority.
pub fn format_windows<Z: AsRef<[u8]> + ?Sized>(
    pattern: &str,
    parts: DateParts,
    zone: DateZone<'_, Z>,
    locale: &DateLocale,
) -> Result<String, DateFormatError> {
    String::from_utf8(format_windows_bytes(
        pattern.as_bytes(),
        parts,
        zone,
        locale,
    )?)
    .map_err(|_| DateFormatError::InvalidFormat)
}

/// Format raw locale-encoded bytes, retaining final whole-output decoding semantics.
/// Only ASCII directives are interpreted; locale and timezone bytes stay opaque.
pub fn format_windows_bytes<T: AsRef<[u8]>, Z: AsRef<[u8]> + ?Sized>(
    pattern: &[u8],
    parts: DateParts,
    zone: DateZone<'_, Z>,
    locale: &DateLocale<T>,
) -> Result<Vec<u8>, DateFormatError> {
    let days = parts
        .unix_microseconds()
        .map_err(|_| DateFormatError::InvalidDate)?
        .div_euclid(super::MICROS_PER_DAY);
    if zone
        .microseconds
        .is_some_and(|v| v.unsigned_abs() >= 86_400_000_000)
    {
        return Err(DateFormatError::InvalidDate);
    }
    let pattern = pattern.split(|&v| v == 0).next().unwrap_or(b"");
    check_explicit_year(pattern, parts.year, zone.name.map(AsRef::as_ref))?;
    let mut output = Vec::new();
    Context {
        parts,
        zone,
        locale,
        days,
        terminated: Cell::new(false),
    }
    .expand(pattern, &mut output, 0)?;
    Ok(output)
}

/// Check the Windows Python explicit short-year rule before CRT conversion.
/// The byte scan stops at NUL and at an inserted aware-name NUL, preserving
/// datetime wrapper ordering. Other directive validation belongs to formatting.
pub fn check_explicit_year(
    pattern: &[u8], year: u16, zone_name: Option<&[u8]>,
) -> Result<(), DateFormatError> {
    let pattern = pattern.split(|&v| v == 0).next().unwrap_or(b"");
    // Python performs this scan before the CRT validates other directives.
    let mut chars = pattern.iter().copied();
    while let Some(c) = chars.next() {
        if c == b'%' {
            let mut code = chars.next();
            let hash = code == Some(b'#');
            if hash {
                code = chars.next();
            }
            if code == Some(b'Z')
                && !hash
                && zone_name.is_some_and(|name| name.contains(&0))
            {
                break;
            }
            if code == Some(b'y') && year < 1900 {
                return Err(DateFormatError::EarlyYear);
            }
        }
    }
    Ok(())
}

struct Context<'a, T: AsRef<[u8]>, Z: AsRef<[u8]> + ?Sized> {
    parts: DateParts,
    zone: DateZone<'a, Z>,
    locale: &'a DateLocale<T>,
    days: i128,
    terminated: Cell<bool>,
}
fn number(output: &mut Vec<u8>, value: i128, width: usize, hash: bool, space: bool) {
    use std::io::Write;
    if hash {
        let _ = write!(output, "{value}");
    } else if space {
        let _ = write!(output, "{value:width$}");
    } else {
        let _ = write!(output, "{value:0width$}");
    }
}
fn offset(output: &mut Vec<u8>, micros: i64, colon: bool) {
    use std::io::Write;
    let value = micros.unsigned_abs();
    output.push(if micros < 0 { b'-' } else { b'+' });
    let separator = if colon { ":" } else { "" };
    let _ = write!(
        output,
        "{:02}{separator}{:02}",
        value / 3_600_000_000,
        value / 60_000_000 % 60
    );
    if !value.is_multiple_of(60_000_000) {
        let _ = write!(output, "{separator}{:02}", value / 1_000_000 % 60);
        if !value.is_multiple_of(1_000_000) {
            let _ = write!(output, ".{:06}", value % 1_000_000);
        }
    }
}
impl<T: AsRef<[u8]>, Z: AsRef<[u8]> + ?Sized> Context<'_, T, Z> {
    fn expand(
        &self,
        pattern: &[u8],
        output: &mut Vec<u8>,
        depth: u8,
    ) -> Result<(), DateFormatError> {
        if depth > 8 {
            return Err(DateFormatError::InvalidFormat);
        }
        let mut chars = pattern.iter().copied();
        while let Some(c) = chars.next() {
            if self.terminated.get() {
                break;
            }
            if c == b'\0' {
                break;
            }
            if c != b'%' {
                output.push(c);
                continue;
            }
            let mut code = chars.next().ok_or(DateFormatError::InvalidFormat)?;
            let hash = code == b'#';
            if hash {
                code = chars.next().ok_or(DateFormatError::InvalidFormat)?;
            }
            let alternate = matches!(code, b'E' | b'O');
            if alternate {
                code = chars.next().ok_or(DateFormatError::InvalidFormat)?;
            }
            if code == b':' && !hash && !alternate {
                if chars.next() != Some(b'z') {
                    return Err(DateFormatError::InvalidFormat);
                }
                if let Some(value) = self.zone.microseconds {
                    offset(output, value, true);
                }
                continue;
            }
            let p = self.parts;
            let weekday = (self.days + 3).rem_euclid(7) as usize;
            let ordinal = self.days - civil_days(i64::from(p.year), 1, 1) + 1;
            let iso = || {
                let thursday = self.days + 3 - weekday as i128;
                let year = civil_parts(thursday * 86_400_000_000)
                    .map_err(|_| DateFormatError::InvalidDate)?
                    .year;
                Ok::<_, DateFormatError>((
                    year,
                    (thursday - civil_days(i64::from(year), 1, 1)) / 7 + 1,
                ))
            };
            let pattern: Option<&[u8]> = match code {
                b'a' => {
                    output.extend_from_slice(self.locale.abbreviated_weekdays[weekday].as_ref());
                    None
                }
                b'A' => {
                    output.extend_from_slice(self.locale.weekdays[weekday].as_ref());
                    None
                }
                b'b' | b'h' => {
                    output.extend_from_slice(
                        self.locale.abbreviated_months[usize::from(p.month - 1)].as_ref(),
                    );
                    None
                }
                b'B' => {
                    output.extend_from_slice(self.locale.months[usize::from(p.month - 1)].as_ref());
                    None
                }
                b'p' => {
                    output
                        .extend_from_slice(self.locale.periods[usize::from(p.hour >= 12)].as_ref());
                    None
                }
                b'Y' => {
                    number(output, p.year.into(), 4, hash, false);
                    None
                }
                b'C' => {
                    number(output, (p.year / 100).into(), 2, hash, false);
                    None
                }
                b'y' => {
                    number(output, (p.year % 100).into(), 2, hash, false);
                    None
                }
                b'm' => {
                    number(output, p.month.into(), 2, hash, false);
                    None
                }
                b'd' | b'e' => {
                    number(output, p.day.into(), 2, hash, code == b'e');
                    None
                }
                b'H' => {
                    number(output, p.hour.into(), 2, hash, false);
                    None
                }
                b'I' => {
                    number(output, ((p.hour + 11) % 12 + 1).into(), 2, hash, false);
                    None
                }
                b'M' => {
                    number(output, p.minute.into(), 2, hash, false);
                    None
                }
                b'S' => {
                    number(output, p.second.into(), 2, hash, false);
                    None
                }
                b'j' => {
                    number(output, ordinal, 3, hash, false);
                    None
                }
                b'w' => {
                    number(output, ((weekday + 1) % 7) as i128, 1, false, false);
                    None
                }
                b'u' => {
                    number(output, weekday as i128 + 1, 1, false, false);
                    None
                }
                b'U' | b'W' => {
                    let day = if code == b'U' {
                        (weekday + 1) % 7
                    } else {
                        weekday
                    };
                    number(output, (ordinal - 1 + 7 - day as i128) / 7, 2, hash, false);
                    None
                }
                b'G' => {
                    number(output, iso()?.0.into(), 4, false, false);
                    None
                }
                b'g' => {
                    number(output, (iso()?.0 % 100).into(), 2, false, false);
                    None
                }
                b'V' => {
                    number(output, iso()?.1, 2, hash, false);
                    None
                }
                b'f' if !hash && !alternate => {
                    number(output, p.microsecond.into(), 6, false, false);
                    None
                }
                b'z' => {
                    if hash || alternate {
                        output.extend_from_slice(self.zone.process_offset.as_ref());
                    } else if let Some(value) = self.zone.microseconds {
                        offset(output, value, false);
                    }
                    None
                }
                b'Z' => {
                    let name = if hash || alternate {
                        self.zone.process_name.as_ref()
                    } else {
                        self.zone.name.map(AsRef::as_ref).unwrap_or(b"")
                    };
                    if let Some(end) = name.iter().position(|&v| v == 0) {
                        output.extend_from_slice(&name[..end]);
                        self.terminated.set(true);
                    } else {
                        output.extend_from_slice(name);
                    }
                    None
                }
                b'%' => {
                    output.push(b'%');
                    None
                }
                b'n' => {
                    output.push(b'\n');
                    None
                }
                b't' => {
                    output.push(b'\t');
                    None
                }
                b'x' => Some(if hash {
                    self.locale.long_date.as_ref()
                } else {
                    self.locale.date.as_ref()
                }),
                b'c' => Some(if hash {
                    self.locale.long_date_time.as_ref()
                } else {
                    self.locale.date_time.as_ref()
                }),
                b'X' => Some(self.locale.time.as_ref()),
                b'D' => Some(if hash { b"%#m/%#d/%#y" } else { b"%m/%d/%y" }),
                b'F' => Some(if hash { b"%#Y-%#m-%#d" } else { b"%Y-%m-%d" }),
                b'R' => Some(if hash { b"%#H:%#M" } else { b"%H:%M" }),
                b'T' => Some(if hash { b"%#H:%#M:%#S" } else { b"%H:%M:%S" }),
                b'r' => Some(if hash {
                    b"%#I:%#M:%#S %p"
                } else {
                    b"%I:%M:%S %p"
                }),
                _ => return Err(DateFormatError::InvalidFormat),
            };
            if let Some(pattern) = pattern {
                self.expand(pattern, output, depth + 1)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn locale() -> DateLocale {
        DateLocale {
            abbreviated_weekdays: ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"]
                .map(String::from),
            weekdays: [
                "Monday",
                "Tuesday",
                "Wednesday",
                "Thursday",
                "Friday",
                "Saturday",
                "Sunday",
            ]
            .map(String::from),
            abbreviated_months: [
                "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
            ]
            .map(String::from),
            months: [
                "January",
                "February",
                "March",
                "April",
                "May",
                "June",
                "July",
                "August",
                "September",
                "October",
                "November",
                "December",
            ]
            .map(String::from),
            periods: ["AM", "PM"].map(String::from),
            date: "%m/%d/%y".into(),
            time: "%H:%M:%S".into(),
            date_time: "%a %b %e %H:%M:%S %Y".into(),
            long_date: "%A, %B %d, %Y".into(),
            long_date_time: "%A, %B %d, %Y %H:%M:%S".into(),
        }
    }

    #[test]
    fn windows_datetime_directives_match_independent_outputs() {
        type Reference = (
            [u32; 7],
            Option<i64>,
            Option<&'static str>,
            &'static str,
            &'static str,
            &'static str,
            Result<&'static str, DateFormatError>,
        );
        let cases: &[Reference] = include!("format_reference.rs");
        let locale = locale();
        for &(p, microseconds, name, process_offset, process_name, pattern, expected) in cases {
            let parts = DateParts {
                year: p[0] as u16,
                month: p[1] as u8,
                day: p[2] as u8,
                hour: p[3] as u8,
                minute: p[4] as u8,
                second: p[5] as u8,
                microsecond: p[6],
            };
            let zone = DateZone {
                microseconds,
                name,
                process_offset,
                process_name,
            };
            let actual = format_windows(pattern, parts, zone, &locale);
            assert_eq!(
                actual.as_deref(),
                expected.as_deref(),
                "{parts:?}, {pattern:?}"
            );
        }
    }

    #[test]
    fn unicode_tex_wrapper_matches_independent_products() {
        let cases: &[(&[u32], &[u32])] = include!("tex_reference.rs");
        for &(input, expected) in cases {
            assert_eq!(wrap_tex_codepoints(input), expected, "{input:?}");
            if let Some(text) = input
                .iter()
                .copied()
                .map(char::from_u32)
                .collect::<Option<String>>()
            {
                let actual: Vec<u32> = wrap_tex(&text).chars().map(|c| c as u32).collect();
                assert_eq!(actual, expected);
            }
        }
    }

    #[test]
    fn raw_locale_bytes_match_independent_windows_outputs() {
        fn fields<const N: usize>(source: &[&[u8]], start: usize) -> [Vec<u8>; N] {
            std::array::from_fn(|i| source[start + i].to_vec())
        }
        let resources: &[&[&[u8]]] = include!("format_bytes_locales.rs");
        let locales: Vec<DateLocale<Vec<u8>>> = resources
            .iter()
            .map(|source| DateLocale {
                abbreviated_weekdays: fields(source, 0),
                weekdays: fields(source, 7),
                abbreviated_months: fields(source, 14),
                months: fields(source, 26),
                periods: fields(source, 38),
                date: Vec::new(),
                time: Vec::new(),
                date_time: Vec::new(),
                long_date: Vec::new(),
                long_date_time: Vec::new(),
            })
            .collect();
        type Reference = (
            usize,
            [u32; 7],
            &'static [u8],
            Result<&'static [u8], DateFormatError>,
        );
        let cases: &[Reference] = include!("format_bytes_reference.rs");
        for &(resource, p, pattern, ref expected) in cases {
            let parts = DateParts {
                year: p[0] as u16,
                month: p[1] as u8,
                day: p[2] as u8,
                hour: p[3] as u8,
                minute: p[4] as u8,
                second: p[5] as u8,
                microsecond: p[6],
            };
            let zone = DateZone::<[u8]> {
                microseconds: None,
                name: None,
                process_offset: b"",
                process_name: b"",
            };
            let actual = format_windows_bytes(pattern, parts, zone, &locales[resource]);
            assert_eq!(
                actual.as_deref(),
                expected.as_deref(),
                "resource {resource}, {parts:?}, {pattern:?}"
            );
        }
    }

    #[test]
    fn invalid_resources_and_dates_return_typed_failures() {
        let mut locale = locale();
        let mut parts = DateParts {
            year: 2024,
            month: 2,
            day: 29,
            hour: 0,
            minute: 0,
            second: 0,
            microsecond: 0,
        };
        let zone = DateZone {
            microseconds: Some(0),
            name: Some("UTC"),
            process_offset: "",
            process_name: "",
        };
        locale.date = "%x".into();
        assert_eq!(
            format_windows("%x", parts, zone, &locale),
            Err(DateFormatError::InvalidFormat)
        );
        parts.day = 30;
        assert_eq!(
            format_windows("", parts, zone, &locale),
            Err(DateFormatError::InvalidDate)
        );
    }
}
