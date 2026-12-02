//! Calendar formatting from immutable locale and timezone declarations.
use super::{DateParts, civil_parts};
use crate::solve::range::calendar::civil_days;
use std::cell::Cell;

/// Calendar names and expansion patterns, captured when locale inputs change.
#[derive(Clone, Debug)]
pub struct DateLocale {
    /// Monday-first abbreviated weekday names.
    pub abbreviated_weekdays: [String; 7],
    /// Monday-first weekday names.
    pub weekdays: [String; 7],
    /// January-first abbreviated month names.
    pub abbreviated_months: [String; 12],
    /// January-first month names.
    pub months: [String; 12],
    /// Before-noon and after-noon names.
    pub periods: [String; 2],
    /// Short date pattern, expanded without Python's explicit-year precheck.
    pub date: String,
    /// Time pattern.
    pub time: String,
    /// Combined date/time pattern.
    pub date_time: String,
    /// Long date pattern selected by Windows `%#x`.
    pub long_date: String,
    /// Long combined pattern selected by Windows `%#c`.
    pub long_date_time: String,
}

/// Timezone strings after the host has declared the selected offset policy.
#[derive(Clone, Copy, Debug)]
pub struct DateZone<'a> {
    /// Aware datetime UTC offset; absent for a naive datetime.
    pub microseconds: Option<i64>,
    /// Aware datetime name; absent for a naive datetime.
    pub name: Option<&'a str>,
    /// Process timezone offset used by CRT directives with E/O/# modifiers.
    pub process_offset: &'a str,
    /// Process timezone name used by CRT directives with E/O/# modifiers.
    pub process_name: &'a str,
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
    let mut body = String::new();
    let mut in_word = false;
    for c in text.chars() {
        if c.is_ascii_alphabetic() != in_word {
            body.push_str(if in_word { "$\\mathdefault{" } else { "}$" });
            in_word = !in_word;
        }
        match c {
            '-' => body.push_str("{-}"),
            ':' => body.push_str("{:}"),
            ' ' => body.push_str("\\;"),
            _ => body.push(c),
        }
    }
    if in_word {
        body.push_str("$\\mathdefault{");
    }
    format!("$\\mathdefault{{{body}}}$").replace("$\\mathdefault{}$", "")
}

/// Format a Windows CPython datetime product without consulting process state.
/// Locale/timezone resources belong to the caller's input authority.
pub fn format_windows(
    pattern: &str,
    parts: DateParts,
    zone: DateZone<'_>,
    locale: &DateLocale,
) -> Result<String, DateFormatError> {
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
    let pattern = pattern.split('\0').next().unwrap_or("");
    // Python performs this scan before the CRT validates other directives.
    let mut chars = pattern.chars();
    while let Some(c) = chars.next() {
        if c == '%' {
            let mut code = chars.next();
            let hash = code == Some('#');
            if hash {
                code = chars.next();
            }
            if code == Some('Z') && !hash && zone.name.is_some_and(|name| name.contains('\0')) {
                break;
            }
            if code == Some('y') && parts.year < 1900 {
                return Err(DateFormatError::EarlyYear);
            }
        }
    }
    let mut output = String::new();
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

struct Context<'a> {
    parts: DateParts,
    zone: DateZone<'a>,
    locale: &'a DateLocale,
    days: i128,
    terminated: Cell<bool>,
}
fn number(output: &mut String, value: i128, width: usize, hash: bool, space: bool) {
    use std::fmt::Write;
    if hash {
        let _ = write!(output, "{value}");
    } else if space {
        let _ = write!(output, "{value:width$}");
    } else {
        let _ = write!(output, "{value:0width$}");
    }
}
fn offset(output: &mut String, micros: i64, colon: bool) {
    use std::fmt::Write;
    let value = micros.unsigned_abs();
    output.push(if micros < 0 { '-' } else { '+' });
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
impl Context<'_> {
    fn expand(&self, pattern: &str, output: &mut String, depth: u8) -> Result<(), DateFormatError> {
        if depth > 8 {
            return Err(DateFormatError::InvalidFormat);
        }
        let mut chars = pattern.chars();
        while let Some(c) = chars.next() {
            if self.terminated.get() {
                break;
            }
            if c == '\0' {
                break;
            }
            if c != '%' {
                output.push(c);
                continue;
            }
            let mut code = chars.next().ok_or(DateFormatError::InvalidFormat)?;
            let hash = code == '#';
            if hash {
                code = chars.next().ok_or(DateFormatError::InvalidFormat)?;
            }
            let alternate = matches!(code, 'E' | 'O');
            if alternate {
                code = chars.next().ok_or(DateFormatError::InvalidFormat)?;
            }
            if code == ':' && !hash && !alternate {
                if chars.next() != Some('z') {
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
            let pattern: Option<&str> = match code {
                'a' => {
                    output.push_str(&self.locale.abbreviated_weekdays[weekday]);
                    None
                }
                'A' => {
                    output.push_str(&self.locale.weekdays[weekday]);
                    None
                }
                'b' | 'h' => {
                    output.push_str(&self.locale.abbreviated_months[usize::from(p.month - 1)]);
                    None
                }
                'B' => {
                    output.push_str(&self.locale.months[usize::from(p.month - 1)]);
                    None
                }
                'p' => {
                    output.push_str(&self.locale.periods[usize::from(p.hour >= 12)]);
                    None
                }
                'Y' => {
                    number(output, p.year.into(), 4, hash, false);
                    None
                }
                'C' => {
                    number(output, (p.year / 100).into(), 2, hash, false);
                    None
                }
                'y' => {
                    number(output, (p.year % 100).into(), 2, hash, false);
                    None
                }
                'm' => {
                    number(output, p.month.into(), 2, hash, false);
                    None
                }
                'd' | 'e' => {
                    number(output, p.day.into(), 2, hash, code == 'e');
                    None
                }
                'H' => {
                    number(output, p.hour.into(), 2, hash, false);
                    None
                }
                'I' => {
                    number(output, ((p.hour + 11) % 12 + 1).into(), 2, hash, false);
                    None
                }
                'M' => {
                    number(output, p.minute.into(), 2, hash, false);
                    None
                }
                'S' => {
                    number(output, p.second.into(), 2, hash, false);
                    None
                }
                'j' => {
                    number(output, ordinal, 3, hash, false);
                    None
                }
                'w' => {
                    number(output, ((weekday + 1) % 7) as i128, 1, false, false);
                    None
                }
                'u' => {
                    number(output, weekday as i128 + 1, 1, false, false);
                    None
                }
                'U' | 'W' => {
                    let day = if code == 'U' {
                        (weekday + 1) % 7
                    } else {
                        weekday
                    };
                    number(output, (ordinal - 1 + 7 - day as i128) / 7, 2, hash, false);
                    None
                }
                'G' => {
                    number(output, iso()?.0.into(), 4, false, false);
                    None
                }
                'g' => {
                    number(output, (iso()?.0 % 100).into(), 2, false, false);
                    None
                }
                'V' => {
                    number(output, iso()?.1, 2, hash, false);
                    None
                }
                'f' if !hash && !alternate => {
                    number(output, p.microsecond.into(), 6, false, false);
                    None
                }
                'z' => {
                    if hash || alternate {
                        output.push_str(self.zone.process_offset);
                    } else if let Some(value) = self.zone.microseconds {
                        offset(output, value, false);
                    }
                    None
                }
                'Z' => {
                    let name = if hash || alternate {
                        self.zone.process_name
                    } else {
                        self.zone.name.unwrap_or("")
                    };
                    if let Some(end) = name.find('\0') {
                        output.push_str(&name[..end]);
                        self.terminated.set(true);
                    } else {
                        output.push_str(name);
                    }
                    None
                }
                '%' => {
                    output.push('%');
                    None
                }
                'n' => {
                    output.push('\n');
                    None
                }
                't' => {
                    output.push('\t');
                    None
                }
                'x' => Some(if hash {
                    &self.locale.long_date
                } else {
                    &self.locale.date
                }),
                'c' => Some(if hash {
                    &self.locale.long_date_time
                } else {
                    &self.locale.date_time
                }),
                'X' => Some(&self.locale.time),
                'D' => Some(if hash { "%#m/%#d/%#y" } else { "%m/%d/%y" }),
                'F' => Some(if hash { "%#Y-%#m-%#d" } else { "%Y-%m-%d" }),
                'R' => Some(if hash { "%#H:%#M" } else { "%H:%M" }),
                'T' => Some(if hash { "%#H:%#M:%#S" } else { "%H:%M:%S" }),
                'r' => Some(if hash {
                    "%#I:%#M:%#S %p"
                } else {
                    "%I:%M:%S %p"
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
