//! Compile immutable locale expansion patterns from fixed metadata observations.
use super::{
    DateParts,
    format::{DateFormatError, DateLocale, DateZone, format_windows_bytes},
};
use std::collections::{HashMap, VecDeque};

/// A fixed metadata observation, independent of user date query values.
pub struct LocaleProbe<'a> {
    /// Civil fields used when reading the locale expansion resource.
    pub parts: DateParts,
    /// Raw locale-encoded output for those fields.
    pub output: &'a [u8],
}

/// Infer an ASCII-directive template without interpreting opaque literal bytes.
/// Callers supply diverse fixed dates spanning calendar fields and AM/PM states.
/// Every accepted template reproduces every supplied metadata observation.
pub fn compile_pattern<T: AsRef<[u8]>>(
    locale: &DateLocale<T>,
    probes: &[LocaleProbe<'_>],
) -> Result<Vec<u8>, DateFormatError> {
    if probes.is_empty() {
        return Err(DateFormatError::InvalidFormat);
    }
    let zone = DateZone::<[u8]> {
        microseconds: None,
        name: None,
        process_offset: b"",
        process_name: b"",
    };
    let mut fields = Vec::new();
    for directive in [
        "%Y", "%#Y", "%y", "%#y", "%B", "%b", "%m", "%#m", "%d", "%#d", "%e", "%A", "%a", "%H",
        "%#H", "%I", "%#I", "%M", "%#M", "%S", "%#S", "%p",
    ] {
        let mut values = Vec::with_capacity(probes.len());
        for probe in probes {
            // Locale expansions may use a short year before 1900; only the
            // explicit outer Python format performs the early-year precheck.
            let value = if directive.ends_with('y') && probe.parts.year < 1900 {
                if directive == "%y" {
                    format!("{:02}", probe.parts.year % 100).into_bytes()
                } else {
                    (probe.parts.year % 100).to_string().into_bytes()
                }
            } else {
                format_windows_bytes(directive.as_bytes(), probe.parts, zone, locale)?
            };
            values.push(value);
        }
        if values.iter().any(|v| !v.is_empty()) {
            fields.push((directive.as_bytes(), values));
        }
    }
    type Previous = (Vec<usize>, Vec<u8>);
    let start = vec![0; probes.len()];
    let mut previous: HashMap<Vec<usize>, Option<Previous>> = HashMap::new();
    previous.insert(start.clone(), None);
    let mut pending = VecDeque::from([start]);
    while let Some(position) = pending.pop_front() {
        if probes
            .iter()
            .zip(&position)
            .all(|(p, &i)| i == p.output.len())
        {
            let mut fragments = Vec::new();
            let mut cursor = position;
            while let Some(Some((parent, fragment))) = previous.get(&cursor) {
                fragments.push(fragment.clone());
                cursor = parent.clone();
            }
            fragments.reverse();
            return Ok(fragments.concat());
        }
        let mut next: Vec<(Vec<usize>, Vec<u8>)> = Vec::new();
        for (directive, values) in &fields {
            if probes
                .iter()
                .zip(&position)
                .zip(values)
                .all(|((p, &i), v)| p.output[i..].starts_with(v))
            {
                next.push((
                    position
                        .iter()
                        .zip(values)
                        .map(|(&i, v)| i + v.len())
                        .collect(),
                    directive.to_vec(),
                ));
            }
        }
        if let Some(&literal) = probes[0].output.get(position[0])
            && probes
                .iter()
                .zip(&position)
                .all(|(p, &i)| p.output.get(i) == Some(&literal))
        {
            next.push((
                position.iter().map(|i| i + 1).collect(),
                if literal == b'%' {
                    b"%%".to_vec()
                } else {
                    vec![literal]
                },
            ));
        }
        for (target, fragment) in next {
            if let std::collections::hash_map::Entry::Vacant(entry) = previous.entry(target.clone())
            {
                entry.insert(Some((position.clone(), fragment)));
                pending.push_back(target);
            }
        }
    }
    Err(DateFormatError::InvalidFormat)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn parts(p: [u32; 7]) -> DateParts {
        DateParts {
            year: p[0] as u16,
            month: p[1] as u8,
            day: p[2] as u8,
            hour: p[3] as u8,
            minute: p[4] as u8,
            second: p[5] as u8,
            microsecond: p[6],
        }
    }
    fn fields<const N: usize>(source: &[&[u8]], start: usize) -> [Vec<u8>; N] {
        std::array::from_fn(|i| source[start + i].to_vec())
    }
    #[test]
    fn inferred_resources_match_separate_calendar_queries() {
        type Probe = (usize, [u32; 7], [&'static [u8]; 5]);
        type Reference = (usize, [u32; 7], &'static [u8], &'static [u8]);
        let resources: &[&[&[u8]]] = include!("format_bytes_locales.rs");
        let metadata: &[Probe] = include!("locale_pattern_probes.rs");
        let reference: &[Reference] = include!("locale_pattern_reference.rs");
        let mut locales = Vec::new();
        for (index, source) in resources.iter().enumerate() {
            let mut locale = DateLocale {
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
            };
            for column in 0..5 {
                let probes: Vec<_> = metadata
                    .iter()
                    .filter(|p| p.0 == index)
                    .map(|p| LocaleProbe {
                        parts: parts(p.1),
                        output: p.2[column],
                    })
                    .collect();
                let pattern = compile_pattern(&locale, &probes)
                    .unwrap_or_else(|e| panic!("resource {index}, column {column}: {e}"));
                match column {
                    0 => locale.date = pattern,
                    1 => locale.time = pattern,
                    2 => locale.date_time = pattern,
                    3 => locale.long_date = pattern,
                    _ => locale.long_date_time = pattern,
                }
            }
            locales.push(locale);
        }
        for &(index, p, pattern, expected) in reference {
            let zone = DateZone::<[u8]> {
                microseconds: None,
                name: None,
                process_offset: b"",
                process_name: b"",
            };
            let actual = format_windows_bytes(pattern, parts(p), zone, &locales[index]);
            assert_eq!(
                actual.as_deref(),
                Ok(expected),
                "resource {index}, {p:?}, {pattern:?}"
            );
        }
    }
}
