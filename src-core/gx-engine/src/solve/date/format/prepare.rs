//! Datetime-only directive preprocessing before locale encoding.
//! The CRT stage consumes the resulting pattern as one complete byte string.
use super::offset;

/// Unicode input whose strict UTF-8 validation failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    /// The original pattern is validated in full, including text beyond NUL.
    Pattern,
    /// A timezone name is validated only when an unescaped `%Z` is reached.
    ZoneName,
}
/// A recoverable preprocessing failure, retaining the original Unicode span.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrepareError {
    /// Consecutive surrogate code points cannot be encoded as strict UTF-8.
    Unicode {
        /// Original input resource.
        field: Field,
        /// First invalid code point.
        start: usize,
        /// End of the consecutive invalid span.
        end: usize,
    },
    /// A code point or selected datetime field is outside its declaration range.
    Declaration,
}

fn validate(text: &[u32], field: Field) -> Result<(), PrepareError> {
    let mut index = 0;
    while index < text.len() {
        let c = text[index];
        if c > 0x10ffff {
            return Err(PrepareError::Declaration);
        }
        if (0xd800..=0xdfff).contains(&c) {
            let start = index;
            while index < text.len() && (0xd800..=0xdfff).contains(&text[index]) {
                index += 1;
            }
            return Err(PrepareError::Unicode {
                field,
                start,
                end: index,
            });
        }
        index += 1;
    }
    Ok(())
}

/// Expand `%f`, `%z`, `%:z` and `%Z` from immutable datetime inputs.
/// Other directives and percent pairs remain for the downstream CRT stage.
/// The caller owns extension callbacks and resolves their values before this
/// pure stage; no locale state, date query, Python object or cache is retained.
pub fn pattern(
    source: &[u32],
    microsecond: u32,
    utc_offset: Option<i64>,
    zone_name: Option<&[u32]>,
) -> Result<Vec<u32>, PrepareError> {
    validate(source, Field::Pattern)?;
    let mut output = Vec::new();
    let mut index = 0;
    let mut escaped_name = None;
    while index < source.len() && source[index] != 0 {
        let c = source[index];
        index += 1;
        if c != u32::from(b'%') || index == source.len() || source[index] == 0 {
            output.push(c);
            continue;
        }
        let code = source[index];
        index += 1;
        match code {
            102 => {
                if microsecond >= 1_000_000 {
                    return Err(PrepareError::Declaration);
                }
                let text = format!("{microsecond:06}");
                output.extend(text.bytes().map(u32::from));
            }
            122 | 58 if code == 122 || source.get(index) == Some(&122) => {
                let colon = code == 58;
                if colon {
                    index += 1;
                }
                if let Some(value) = utc_offset {
                    if value.unsigned_abs() >= 86_400_000_000 {
                        return Err(PrepareError::Declaration);
                    }
                    let mut text = Vec::new();
                    offset(&mut text, value, colon);
                    output.extend(text.into_iter().map(u32::from));
                }
            }
            90 => {
                if let Some(name) = zone_name {
                    if escaped_name.is_none() {
                        let mut escaped = Vec::new();
                        for &unit in name {
                            escaped.push(unit);
                            if unit == u32::from(b'%') {
                                escaped.push(unit);
                            }
                        }
                        validate(&escaped, Field::ZoneName)?;
                        escaped_name = Some(escaped);
                    }
                    if let Some(name) = &escaped_name {
                        output.extend_from_slice(name);
                    }
                }
            }
            _ => {
                output.push(u32::from(b'%'));
                output.push(code);
            }
        }
    }
    output.truncate(output.iter().position(|&c| c == 0).unwrap_or(output.len()));
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn matches_independent_cpython_wrapper_patterns() {
        type Reference = (
            &'static [u32],
            u32,
            Option<i64>,
            Option<&'static [u32]>,
            Result<&'static [u32], PrepareError>,
        );
        let references: &[Reference] = include!("prepare_reference.rs");
        for (source, microsecond, offset, name, expected) in references {
            assert_eq!(
                pattern(source, *microsecond, *offset, *name).as_deref(),
                expected.as_deref(),
                "pattern {source:?}, offset {offset:?}, name {name:?}"
            );
        }
    }
}
