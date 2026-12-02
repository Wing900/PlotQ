//! Frozen comparisons against dateutil wall queries and Matplotlib num2date.
use super::*;
#[allow(clippy::type_complexity)]
struct ZoneCase {
    name: &'static str,
    offsets: &'static [(i64, i64, &'static str)],
    before: usize,
    first_local: i64,
    transitions: &'static [(i64, usize)],
    tail: ZoneTail,
    wall: &'static [([i64; 7], bool, i64, &'static str)],
    ordinals: &'static [(&'static str, f64, [i64; 7], bool, i64, &'static str)],
}
fn parts(p: [i64; 7]) -> DateParts {
    DateParts {
        year: p[0] as u16,
        month: p[1] as u8,
        day: p[2] as u8,
        hour: p[3] as u8,
        minute: p[4] as u8,
        second: p[5] as u8,
        microsecond: p[6] as u32,
    }
}
fn zone(reference: &ZoneCase) -> Result<ZoneTable, DateError> {
    ZoneTable::new(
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
    )?
    .with_first_local_offset(reference.first_local)
}
#[test]
fn independent_wall_offsets_and_local_ordinal_rounding() -> Result<(), DateError> {
    use crate::solve::range::calendar::epoch_unix_microseconds;
    let mut wall_count = 0;
    let mut ordinal_count = 0;
    for reference in include!("zoned_reference.rs") {
        let zone = zone(reference)?;
        for &(p, fold, expected_offset, expected_name) in reference.wall {
            let index = zone.local_offset(parts(p), fold)?;
            let offset = &zone.offsets()[index];
            assert_eq!(
                (offset.microseconds, offset.name.as_str()),
                (expected_offset, expected_name),
                "{} wall={p:?} fold={fold}",
                reference.name
            );
            wall_count += 1;
        }
        for &(epoch, ordinal, p, fold, expected_offset, expected_name) in reference.ordinals {
            let epoch_value = epoch_unix_microseconds(epoch).map_err(|_| DateError::Overflow)?;
            let actual = zoned_parts(ordinal, epoch_value, &zone)?;
            let offset = &zone.offsets()[actual.offset];
            assert_eq!(
                (
                    actual.parts,
                    actual.fold,
                    offset.microseconds,
                    offset.name.as_str()
                ),
                (parts(p), fold, expected_offset, expected_name),
                "{} {epoch} ordinal={ordinal}",
                reference.name
            );
            ordinal_count += 1;
        }
    }
    assert_eq!(wall_count, 41578);
    assert_eq!(ordinal_count, 32301);
    Ok(())
}
