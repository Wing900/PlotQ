//! Gregorian epoch metadata for date-locator range defaults.
use crate::solve::AxisError;

fn invalid() -> AxisError {
    AxisError::InvalidParameter { name: "date epoch" }
}

/// Convert the Unix date origin into Matplotlib's configured ISO epoch units.
/// Epoch parsing follows the second precision used by date2num for its origin.
pub fn unix_origin_days(epoch: &str) -> Result<f64, AxisError> {
    let text = epoch.trim();
    let (date, time) = text.split_once(['T', ' ']).unwrap_or((text, ""));
    let sign_end = usize::from(date.starts_with(['-', '+']));
    let year_end = date[sign_end..]
        .find('-')
        .map_or(date.len(), |i| sign_end + i);
    let year: i64 = date[..year_end].parse().map_err(|_| invalid())?;
    let mut rest = date[year_end..].trim_start_matches('-').split('-');
    let month = match rest.next() {
        Some("") | None => 1_i64,
        Some(v) => v.parse().map_err(|_| invalid())?,
    };
    let day = match rest.next() {
        None => 1_i64,
        Some(v) => v.parse().map_err(|_| invalid())?,
    };
    if rest.next().is_some() || !(1..=12).contains(&month) {
        return Err(invalid());
    }
    let leap = year.rem_euclid(4) == 0 && (year.rem_euclid(100) != 0 || year.rem_euclid(400) == 0);
    let days = match month {
        2 => {
            if leap {
                29
            } else {
                28
            }
        }
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    if day < 1 || day > days {
        return Err(invalid());
    }
    let (clock, zone) = if let Some(clock) = time.strip_suffix('Z') {
        (clock, "")
    } else if let Some(index) = time.find(['+', '-']) {
        (&time[..index], &time[index..])
    } else {
        (time, "")
    };
    let mut fields = clock.split(':');
    let hour = match fields.next() {
        Some("") | None => 0_i64,
        Some(v) => v.parse().map_err(|_| invalid())?,
    };
    let minute = match fields.next() {
        None => 0_i64,
        Some(v) => v.parse().map_err(|_| invalid())?,
    };
    let second = match fields.next() {
        None => 0_i64,
        Some(v) => v
            .split('.')
            .next()
            .ok_or_else(invalid)?
            .parse()
            .map_err(|_| invalid())?,
    };
    if fields.next().is_some()
        || !(0..24).contains(&hour)
        || !(0..60).contains(&minute)
        || !(0..60).contains(&second)
    {
        return Err(invalid());
    }
    let offset = if zone.is_empty() {
        0_i64
    } else {
        let sign = if zone.starts_with('-') { -1 } else { 1 };
        let digits = zone[1..].replace(':', "");
        if digits.len() != 2 && digits.len() != 4 {
            return Err(invalid());
        }
        let h: i64 = digits[..2].parse().map_err(|_| invalid())?;
        let m: i64 = if digits.len() == 4 {
            digits[2..].parse().map_err(|_| invalid())?
        } else {
            0
        };
        if h > 23 || m > 59 {
            return Err(invalid());
        }
        sign * (h * 3600 + m * 60)
    };
    let days = civil_days(year, month, day);
    let seconds = days * 86400 + i128::from(hour * 3600 + minute * 60 + second - offset);
    Ok(-(seconds as f64) / 86400.)
}

fn civil_days(year: i64, month: i64, day: i64) -> i128 {
    let year = i128::from(year) - i128::from(month <= 2);
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let month = i128::from(month + if month > 2 { -3 } else { 9 });
    let day_of_year = (153 * month + 2) / 5 + i128::from(day) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146097 + day_of_era - 719468
}

/// Days per recurrence unit; frequency values match the public dateutil constants.
pub fn frequency_days(frequency: i32) -> f64 {
    match frequency {
        0 => 365.,
        1 => 30.,
        2 => 7.,
        3 => 1.,
        4 => 1. / 24.,
        5 => 1. / 1440.,
        6 => 1. / 86400.,
        7 => 1. / 86_400_000_000.,
        _ => -1.,
    }
}
