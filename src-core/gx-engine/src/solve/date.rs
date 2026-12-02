//! Calendar and timezone products from ordinal inputs, without a cache owner.
const MICROS_PER_DAY: i128 = 86_400_000_000;
pub mod format;
pub mod locale;
mod timezone;
#[cfg(test)]
mod zoned_tests;
pub use timezone::{
    AnnualRules, RuleDay, TransitionRule, ZoneOffset, ZoneTable, ZoneTail, ZoneTransition,
    ZonedDate,
};

/// Recoverable failures while decoding a date ordinal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DateError {
    /// NaN or infinity cannot be converted to an integer duration.
    NonFinite,
    /// Duration or epoch arithmetic exceeds its representation.
    Overflow,
    /// The calendar result is outside Python datetime's year range.
    CalendarRange,
    /// A timezone resource has invalid offsets, rules or transition ordering.
    InvalidZone,
    /// Source datetime64/timedelta64 addition exceeds finite int64 storage.
    TimestampOverflow,
}

/// Gregorian civil fields independent of locale, timezone and formatting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DateParts {
    /// Calendar year in 1..=9999.
    pub year: u16,
    /// Month in 1..=12.
    pub month: u8,
    /// Day of month.
    pub day: u8,
    /// Hour in 0..=23.
    pub hour: u8,
    /// Minute in 0..=59.
    pub minute: u8,
    /// Second in 0..=59.
    pub second: u8,
    /// Microseconds in 0..=999999.
    pub microsecond: u32,
}
impl DateParts {
    /// Validate civil fields and encode them on an unzoned Unix microsecond axis.
    pub fn unix_microseconds(self) -> Result<i128, DateError> {
        let days = crate::solve::range::calendar::civil_days(
            i64::from(self.year),
            i64::from(self.month),
            i64::from(self.day),
        );
        let midnight = civil_parts(days * MICROS_PER_DAY)?;
        if (midnight.year, midnight.month, midnight.day) != (self.year, self.month, self.day)
            || self.hour > 23
            || self.minute > 59
            || self.second > 59
            || self.microsecond > 999_999
        {
            return Err(DateError::CalendarRange);
        }
        Ok(days * MICROS_PER_DAY
            + i128::from(self.hour) * 3_600_000_000
            + i128::from(self.minute) * 60_000_000
            + i128::from(self.second) * 1_000_000
            + i128::from(self.microsecond))
    }
}

/// Convert an ordinal to its UTC calendar fields using the upstream rounding
/// boundaries. Epoch microseconds are a resource declaration, parsed by the shared
/// range/calendar helper. Timezone conversion remains a separate stage.
pub fn utc_parts(ordinal: f64, epoch_unix_microseconds: i128) -> Result<DateParts, DateError> {
    let value = ordinal_microseconds(ordinal, epoch_unix_microseconds)?;
    let parts = civil_parts(value)?;
    if ordinal.abs() <= 70. * 365. {
        return Ok(parts);
    }
    let rounded = (f64::from(parts.microsecond) / 20.).round_ties_even() as i128 * 20;
    civil_parts(value - i128::from(parts.microsecond) + rounded)
}

/// Decode the UTC ordinal before local-calendar rounding.
pub fn ordinal_microseconds(
    ordinal: f64,
    epoch_unix_microseconds: i128,
) -> Result<i128, DateError> {
    let micros = ordinal_duration(ordinal)?;
    let value = epoch_unix_microseconds
        .checked_add(i128::from(micros))
        .ok_or(DateError::Overflow)?;
    civil_parts(value)?;
    Ok(value)
}

fn ordinal_duration(ordinal: f64) -> Result<i64, DateError> {
    let micros = (ordinal * MICROS_PER_DAY as f64).round_ties_even();
    if !micros.is_finite() {
        return Err(DateError::NonFinite);
    }
    // NumPy timedelta64(..., 'us') receives a signed 64-bit integer. The upper
    // bound is exclusive because i64::MAX rounds to 2^63 when represented as f64.
    if micros < i64::MIN as f64 || micros >= -(i64::MIN as f64) {
        return Err(DateError::Overflow);
    }
    Ok(micros as i64)
}

/// Source checked datetime64 microsecond addition, including its NaT sentinel.
/// The epoch is explicitly interpreted in microsecond storage for this operation.
pub fn numpy_ordinal_timestamp(
    ordinal: f64,
    epoch_unix_microseconds: i128,
) -> Result<Option<i64>, DateError> {
    let duration = ordinal_duration(ordinal)?;
    let epoch = i64::try_from(epoch_unix_microseconds).map_err(|_| DateError::TimestampOverflow)?;
    if duration == i64::MIN || epoch == i64::MIN {
        return Ok(None);
    }
    let timestamp = epoch
        .checked_add(duration)
        .filter(|&value| value != i64::MIN)
        .ok_or(DateError::TimestampOverflow)?;
    Ok(Some(timestamp))
}

/// Convert UTC to local time before applying Matplotlib's distant-date rounding.
/// A wall-time carry resets fold and resolves the timezone again, as datetime
/// arithmetic does, including imaginary and ambiguous local times.
pub fn zoned_parts(
    ordinal: f64,
    epoch_unix_microseconds: i128,
    zone: &ZoneTable,
) -> Result<ZonedDate, DateError> {
    let raw = ordinal_microseconds(ordinal, epoch_unix_microseconds)?;
    zoned_timestamp(raw, ordinal.abs() > 70. * 365., zone)
}

/// Decode a declared UTC timestamp and optionally round its local microseconds.
pub fn zoned_timestamp(
    raw: i128,
    round_local: bool,
    zone: &ZoneTable,
) -> Result<ZonedDate, DateError> {
    let mut local = zone.from_utc(raw)?;
    if round_local {
        let rounded = (f64::from(local.parts.microsecond) / 20.).round_ties_even() as u32 * 20;
        if rounded == 1_000_000 {
            local.parts = civil_parts(
                local.parts.unix_microseconds()? - i128::from(local.parts.microsecond) + 1_000_000,
            )?;
            local.fold = false;
        } else {
            local.parts.microsecond = rounded;
        }
    }
    local.offset = zone.local_offset(local.parts, local.fold)?;
    Ok(local)
}

fn civil_day(days: i128) -> (i128, u8, u8) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_of_year = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_of_year + 2) / 5 + 1;
    let month = month_of_year + if month_of_year < 10 { 3 } else { -9 };
    let year = year_of_era + era * 400 + i128::from(month <= 2);
    (year, month as u8, day as u8)
}

fn civil_parts(microseconds: i128) -> Result<DateParts, DateError> {
    let (year, month, day) = civil_day(microseconds.div_euclid(MICROS_PER_DAY));
    let time = microseconds.rem_euclid(MICROS_PER_DAY);
    if !(1..=9999).contains(&year) {
        return Err(DateError::CalendarRange);
    }
    Ok(DateParts {
        year: year as u16,
        month,
        day,
        hour: (time / 3_600_000_000) as u8,
        minute: (time / 60_000_000 % 60) as u8,
        second: (time / 1_000_000 % 60) as u8,
        microsecond: (time % 1_000_000) as u32,
    })
}

/// Validate a raw UTC microsecond timestamp against datetime's calendar range.
pub fn utc_timestamp_parts(timestamp: i64) -> Result<DateParts, DateError> {
    civil_parts(i128::from(timestamp))
}

/// Unbounded ISO calendar representation at microsecond precision, for errors.
/// Negative years use the same sign-inclusive minimum width as datetime64.
pub fn iso_microseconds(timestamp: i64) -> String {
    let timestamp = i128::from(timestamp);
    let (year, month, day) = civil_day(timestamp.div_euclid(MICROS_PER_DAY));
    let time = timestamp.rem_euclid(MICROS_PER_DAY);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:06}",
        time / 3_600_000_000,
        time / 60_000_000 % 60,
        time / 1_000_000 % 60,
        time % 1_000_000
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solve::range::calendar::epoch_unix_microseconds;

    #[test]
    fn official_utc_calendar_fields_match() {
        for &(epoch, ordinal, expected) in include!("date_reference.rs") {
            let actual = utc_parts(ordinal, epoch_unix_microseconds(epoch).unwrap()).unwrap();
            assert_eq!(
                [
                    i64::from(actual.year),
                    i64::from(actual.month),
                    i64::from(actual.day),
                    i64::from(actual.hour),
                    i64::from(actual.minute),
                    i64::from(actual.second),
                    i64::from(actual.microsecond)
                ],
                expected,
                "{epoch}, {ordinal}"
            );
        }
    }

    #[test]
    fn nonfinite_and_unrepresentable_durations_are_rejected() {
        assert_eq!(utc_parts(f64::NAN, 0), Err(DateError::NonFinite));
        assert_eq!(utc_parts(f64::INFINITY, 0), Err(DateError::NonFinite));
        assert_eq!(utc_parts(1e10, 0), Err(DateError::Overflow));
        assert_eq!(utc_parts(1., i128::MAX), Err(DateError::Overflow));
    }
}
