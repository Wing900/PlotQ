//! Read-only timezone resources: explicit history and native recurring rules.
use super::{DateError, DateParts, civil_parts};
use crate::solve::range::calendar::civil_days;

/// One named UTC offset, declared independently of a timestamp query.
#[derive(Debug, Clone)]
pub struct ZoneOffset {
    /// Signed UTC offset in microseconds; strictly less than one day.
    pub microseconds: i64,
    /// Signed daylight-saving adjustment, including negative DST.
    pub daylight_microseconds: i64,
    /// Display abbreviation from the resource.
    pub name: String,
}
/// An explicit transition whose following interval uses the indexed offset.
#[derive(Debug, Clone, Copy)]
pub struct ZoneTransition {
    /// Unix UTC second of the transition.
    pub unix_seconds: i64,
    /// Index into the resource's offset table.
    pub offset: usize,
}
/// Calendar component of a POSIX-style recurring transition.
#[derive(Debug, Clone, Copy)]
pub enum RuleDay {
    /// Month, occurrence (5 means last), weekday (Sunday is zero).
    MonthWeekday {
        /// Month in 1..=12.
        month: u8,
        /// Occurrence in 1..=5; five selects the last occurrence.
        week: u8,
        /// Weekday with Sunday represented by zero.
        weekday: u8,
    },
    /// Day number; Julian days start at one and omit February 29.
    Day {
        /// Ordinal day, starting at zero or one according to julian.
        number: u16,
        /// Omit February 29 and use a one-based day count.
        julian: bool,
    },
}
/// A local wall-time transition, with signed times allowed across day boundaries.
#[derive(Debug, Clone, Copy)]
pub struct TransitionRule {
    /// Calendar occurrence.
    pub day: RuleDay,
    /// Local seconds from midnight; may be negative or exceed one day.
    pub at_seconds: i32,
}
impl TransitionRule {
    fn valid(self) -> bool {
        if self.at_seconds.unsigned_abs() >= 7 * 86400 {
            return false;
        }
        match self.day {
            RuleDay::MonthWeekday {
                month,
                week,
                weekday,
            } => (1..=12).contains(&month) && (1..=5).contains(&week) && weekday <= 6,
            RuleDay::Day { number, julian } => (u16::from(julian)..=365).contains(&number),
        }
    }
    fn local_second(self, year: i64) -> i128 {
        let days = match self.day {
            RuleDay::MonthWeekday {
                month,
                week,
                weekday,
            } => {
                let first = civil_days(year, i64::from(month), 1);
                let next = if month == 12 {
                    civil_days(year + 1, 1, 1)
                } else {
                    civil_days(year, i64::from(month) + 1, 1)
                };
                let sunday_weekday = (first + 4).rem_euclid(7);
                let mut day =
                    (i128::from(weekday) - sunday_weekday).rem_euclid(7) + i128::from(week - 1) * 7;
                if day >= next - first {
                    day -= 7;
                }
                first + day
            }
            RuleDay::Day { number, julian } => {
                let mut day = i128::from(number) - i128::from(julian);
                let leap = year.rem_euclid(4) == 0
                    && (year.rem_euclid(100) != 0 || year.rem_euclid(400) == 0);
                if julian && day >= 59 && leap {
                    day += 1;
                }
                civil_days(year, 1, 1) + day
            }
        };
        days * 86400 + i128::from(self.at_seconds)
    }
}
/// Recurring standard/daylight pair after the explicit transition history.
#[derive(Debug, Clone, Copy)]
pub struct AnnualRules {
    /// Standard-time offset index.
    pub standard: usize,
    /// Daylight-time offset index.
    pub daylight: usize,
    /// Start of daylight time in standard wall time.
    pub start: TransitionRule,
    /// End of daylight time in daylight wall time.
    pub end: TransitionRule,
}
/// Behavior after the final declared history entry.
#[derive(Debug, Clone, Copy)]
pub enum ZoneTail {
    /// Constant future offset.
    Offset(usize),
    /// Gregorian recurring transitions, including southern-hemisphere seasons.
    Annual(AnnualRules),
}
/// Local calendar product and its exact resource identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZonedDate {
    /// Wall-time civil fields.
    pub parts: DateParts,
    /// Index of the applicable offset/name in the resource.
    pub offset: usize,
    /// The second occurrence of an ambiguous wall time.
    pub fold: bool,
}
/// Immutable timezone input, with no date/layout cache or process-global state.
#[derive(Debug, Clone)]
pub struct ZoneTable {
    offsets: Vec<ZoneOffset>,
    before: usize,
    transitions: Vec<ZoneTransition>,
    tail: ZoneTail,
}
impl ZoneTable {
    /// Validate the complete declaration before publishing it to an owner.
    pub fn new(
        offsets: Vec<ZoneOffset>,
        before: usize,
        transitions: Vec<ZoneTransition>,
        tail: ZoneTail,
    ) -> Result<Self, DateError> {
        let index_valid = |index| index < offsets.len();
        if !index_valid(before)
            || offsets
                .iter()
                .any(|offset| offset.microseconds.unsigned_abs() >= 86_400_000_000)
            || transitions
                .iter()
                .any(|transition| !index_valid(transition.offset))
            || transitions
                .windows(2)
                .any(|pair| pair[0].unix_seconds >= pair[1].unix_seconds)
        {
            return Err(DateError::InvalidZone);
        }
        let valid_tail = match tail {
            ZoneTail::Offset(index) => index_valid(index),
            ZoneTail::Annual(rules) => {
                index_valid(rules.standard)
                    && index_valid(rules.daylight)
                    && rules.start.valid()
                    && rules.end.valid()
                    && [rules.standard, rules.daylight]
                        .iter()
                        .all(|&index| offsets[index].microseconds % 1_000_000 == 0)
            }
        };
        if !valid_tail {
            return Err(DateError::InvalidZone);
        }
        Ok(Self {
            offsets,
            before,
            transitions,
            tail,
        })
    }
    /// Borrow verified offset/name declarations without rebuilding them per tick.
    pub fn offsets(&self) -> &[ZoneOffset] {
        &self.offsets
    }

    fn annual(&self, rules: AnnualRules, second: i128, year: i64) -> (usize, bool) {
        // dateutil's yearly POSIX evaluator uses the UTC year's own interval
        // except near New Year, where out-of-year rule times need adjacent
        // years. Keeping this boundary also preserves overlapping/all-year rules.
        let year_start = civil_days(year, 1, 1) * 86400;
        let year_end = civil_days(year + 1, 1, 1) * 86400;
        if second >= year_start + 864_000 && second < year_end - 864_000 {
            let standard = self.offsets[rules.standard].microseconds;
            let daylight = self.offsets[rules.daylight].microseconds;
            let start = rules.start.local_second(year) - i128::from(standard / 1_000_000);
            let end = rules.end.local_second(year) - i128::from(daylight / 1_000_000);
            let active = if start < end {
                start <= second && second < end
            } else {
                !(end <= second && second < start)
            };
            let shift = i128::from(daylight) - i128::from(standard);
            let (fold_start, fold_end) = if shift > 0 {
                (end, end * 1_000_000 + shift)
            } else {
                (start, start * 1_000_000 - shift)
            };
            let fold = fold_start <= second && second * 1_000_000 < fold_end;
            return (
                if active {
                    rules.daylight
                } else {
                    rules.standard
                },
                fold,
            );
        }
        let mut transitions = [(0_i128, false); 6];
        for (i, year) in [year - 1, year, year + 1].into_iter().enumerate() {
            transitions[2 * i] = (
                rules.start.local_second(year)
                    - i128::from(self.offsets[rules.standard].microseconds / 1_000_000),
                true,
            );
            transitions[2 * i + 1] = (
                rules.end.local_second(year)
                    - i128::from(self.offsets[rules.daylight].microseconds / 1_000_000),
                false,
            );
        }
        transitions.sort_unstable();
        let mut daylight = !transitions[0].1;
        let mut last_change = None;
        let mut index = 0;
        while index < transitions.len() && transitions[index].0 <= second {
            let at = transitions[index].0;
            let mut next = daylight;
            while index < transitions.len() && transitions[index].0 == at {
                next = transitions[index].1;
                index += 1;
            }
            if next != daylight {
                daylight = next;
                last_change = Some(at);
            }
        }
        let (current, previous) = if daylight {
            (rules.daylight, rules.standard)
        } else {
            (rules.standard, rules.daylight)
        };
        let shift = i128::from(self.offsets[previous].microseconds)
            - i128::from(self.offsets[current].microseconds);
        let fold = last_change.is_some_and(|at| shift > (second - at) * 1_000_000);
        (current, fold)
    }

    /// Convert a UTC timestamp to local calendar fields. Rounding and string
    /// presentation are separate date stages; this method performs neither.
    pub fn from_utc(&self, unix_microseconds: i128) -> Result<ZonedDate, DateError> {
        let utc = civil_parts(unix_microseconds)?;
        let second = unix_microseconds.div_euclid(1_000_000);
        let index = self
            .transitions
            .partition_point(|transition| i128::from(transition.unix_seconds) <= second);
        let (offset, fold) = if index == 0 && !self.transitions.is_empty() {
            (self.before, false)
        } else if self.transitions.is_empty()
            || second
                > i128::from(
                    self.transitions
                        .last()
                        .ok_or(DateError::InvalidZone)?
                        .unix_seconds,
                )
        {
            match self.tail {
                ZoneTail::Offset(offset) => {
                    let previous = self
                        .transitions
                        .len()
                        .checked_sub(2)
                        .map_or(self.before, |i| self.transitions[i].offset);
                    let fold = self.transitions.last().is_some_and(|transition| {
                        i128::from(self.offsets[previous].microseconds)
                            - i128::from(self.offsets[offset].microseconds)
                            > (second - i128::from(transition.unix_seconds)) * 1_000_000
                    });
                    (offset, fold)
                }
                ZoneTail::Annual(rules) => {
                    let (offset, mut fold) = self.annual(rules, second, i64::from(utc.year));
                    if !fold && let Some(last) = self.transitions.last() {
                        let previous = self
                            .transitions
                            .len()
                            .checked_sub(2)
                            .map_or(self.before, |i| self.transitions[i].offset);
                        fold = i128::from(self.offsets[previous].microseconds)
                            - i128::from(self.offsets[offset].microseconds)
                            > (second - i128::from(last.unix_seconds)) * 1_000_000;
                    }
                    (offset, fold)
                }
            }
        } else {
            let current = &self.transitions[index - 1];
            let previous = index
                .checked_sub(2)
                .map_or(self.before, |i| self.transitions[i].offset);
            let shift = i128::from(self.offsets[previous].microseconds)
                - i128::from(self.offsets[current.offset].microseconds);
            (
                current.offset,
                shift > (second - i128::from(current.unix_seconds)) * 1_000_000,
            )
        };
        let local = unix_microseconds
            .checked_add(i128::from(self.offsets[offset].microseconds))
            .ok_or(DateError::Overflow)?;
        Ok(ZonedDate {
            parts: civil_parts(local)?,
            offset,
            fold,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct ZoneCase {
        name: &'static str,
        offsets: &'static [(i64, i64, &'static str)],
        before: usize,
        transitions: &'static [(i64, usize)],
        tail: ZoneTail,
        cases: &'static [(i128, [i64; 8], i64, i64, &'static str)],
    }

    #[test]
    fn declared_history_and_native_rules_match_independent_calendar_products() {
        for reference in include!("timezone_reference.rs") {
            let zone = ZoneTable::new(
                reference
                    .offsets
                    .iter()
                    .map(|&(microseconds, daylight_microseconds, name)| ZoneOffset {
                        microseconds,
                        daylight_microseconds,
                        name: name.into(),
                    })
                    .collect(),
                reference.before,
                reference
                    .transitions
                    .iter()
                    .map(|&(unix_seconds, offset)| ZoneTransition {
                        unix_seconds,
                        offset,
                    })
                    .collect(),
                reference.tail,
            )
            .unwrap();
            for &(timestamp, expected, offset, daylight, name) in reference.cases {
                let result = zone.from_utc(timestamp).unwrap();
                let p = result.parts;
                assert_eq!(
                    [
                        i64::from(p.year),
                        i64::from(p.month),
                        i64::from(p.day),
                        i64::from(p.hour),
                        i64::from(p.minute),
                        i64::from(p.second),
                        i64::from(p.microsecond),
                        i64::from(result.fold)
                    ],
                    expected,
                    "{}: {timestamp}",
                    reference.name
                );
                let info = &zone.offsets()[result.offset];
                assert_eq!(
                    (
                        info.microseconds,
                        info.daylight_microseconds,
                        info.name.as_str()
                    ),
                    (offset, daylight, name),
                    "{}: {timestamp}",
                    reference.name
                );
            }
        }
    }

    #[test]
    fn invalid_resources_are_rejected_before_queries() {
        let offset = || ZoneOffset {
            microseconds: 0,
            daylight_microseconds: 0,
            name: "UTC".into(),
        };
        assert!(ZoneTable::new(Vec::new(), 0, Vec::new(), ZoneTail::Offset(0)).is_err());
        assert!(
            ZoneTable::new(
                vec![offset()],
                0,
                vec![
                    ZoneTransition {
                        unix_seconds: 1,
                        offset: 0
                    },
                    ZoneTransition {
                        unix_seconds: 0,
                        offset: 0
                    }
                ],
                ZoneTail::Offset(0)
            )
            .is_err()
        );
        assert!(
            ZoneTable::new(
                vec![ZoneOffset {
                    microseconds: 86_400_000_000,
                    ..offset()
                }],
                0,
                Vec::new(),
                ZoneTail::Offset(0)
            )
            .is_err()
        );
    }

    #[test]
    fn local_calendar_overflow_is_reported_without_wrapping() {
        let zone = ZoneTable::new(
            vec![ZoneOffset {
                microseconds: -1,
                daylight_microseconds: 0,
                name: "negative microsecond".into(),
            }],
            0,
            Vec::new(),
            ZoneTail::Offset(0),
        )
        .unwrap();
        let first = civil_days(1, 1, 1) * super::super::MICROS_PER_DAY;
        assert_eq!(zone.from_utc(first), Err(DateError::CalendarRange));
    }
}
