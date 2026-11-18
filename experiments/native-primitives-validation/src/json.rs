//! Minimal JSON writer and reader.
//!
//! The driver must not add dependencies to the product lock file, and the
//! values it emits are a fixed, small set of shapes: objects, arrays, strings,
//! finite numbers, booleans and null. This module covers exactly those.

use std::collections::BTreeMap;
use std::fmt::Write as _;

/// A JSON value the driver can build and serialize.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// `null`.
    Null,
    /// `true` / `false`.
    Bool(bool),
    /// Finite or non-finite number; non-finite becomes `null`.
    Number(f64),
    /// Integer, kept exact.
    Int(i64),
    /// UTF-8 string.
    Str(String),
    /// Ordered array.
    Array(Vec<Value>),
    /// Object with sorted keys, so output is stable across runs.
    Object(BTreeMap<String, Value>),
}

impl Value {
    /// Object builder from key/value pairs.
    pub fn object<const N: usize>(pairs: [(&str, Value); N]) -> Self {
        let mut map = BTreeMap::new();
        for (key, value) in pairs {
            map.insert(key.to_owned(), value);
        }
        Self::Object(map)
    }

    /// Insert into an object value, creating nothing if `self` is not one.
    pub fn set(&mut self, key: &str, value: Value) {
        if let Self::Object(map) = self {
            map.insert(key.to_owned(), value);
        }
    }

    /// Read a key from an object value.
    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Self::Object(map) => map.get(key),
            _ => None,
        }
    }

    /// Number of elements of an array.
    pub fn len(&self) -> usize {
        match self {
            Self::Array(items) => items.len(),
            _ => 0,
        }
    }

    /// Numeric value, widening integers.
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Number(value) => Some(*value),
            Self::Int(value) => Some(*value as f64),
            _ => None,
        }
    }

    /// String contents.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::Str(value) => Some(value),
            _ => None,
        }
    }

    /// Boolean contents.
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(value) => Some(*value),
            _ => None,
        }
    }

    /// Array contents.
    pub fn as_array(&self) -> Option<&[Value]> {
        match self {
            Self::Array(items) => Some(items),
            _ => None,
        }
    }

    /// Serialize compactly.
    pub fn to_json(&self) -> String {
        let mut out = String::new();
        write_value(&mut out, self);
        out
    }

    /// Serialize with two-space indentation.
    pub fn to_json_pretty(&self) -> String {
        let mut out = String::new();
        write_pretty(&mut out, self, 0);
        out.push('\n');
        out
    }
}

impl From<&str> for Value {
    fn from(value: &str) -> Self {
        Self::Str(value.to_owned())
    }
}

impl From<String> for Value {
    fn from(value: String) -> Self {
        Self::Str(value)
    }
}

impl From<bool> for Value {
    fn from(value: bool) -> Self {
        Self::Bool(value)
    }
}

impl From<u64> for Value {
    fn from(value: u64) -> Self {
        Self::Int(i64::try_from(value).unwrap_or(i64::MAX))
    }
}

impl From<u32> for Value {
    fn from(value: u32) -> Self {
        Self::Int(i64::from(value))
    }
}

impl From<u8> for Value {
    fn from(value: u8) -> Self {
        Self::Int(i64::from(value))
    }
}

impl From<usize> for Value {
    fn from(value: usize) -> Self {
        Self::Int(i64::try_from(value).unwrap_or(i64::MAX))
    }
}

impl From<f64> for Value {
    fn from(value: f64) -> Self {
        Self::Number(value)
    }
}

impl From<Vec<Value>> for Value {
    fn from(value: Vec<Value>) -> Self {
        Self::Array(value)
    }
}

fn write_value(out: &mut String, value: &Value) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(true) => out.push_str("true"),
        Value::Bool(false) => out.push_str("false"),
        Value::Number(number) => {
            if number.is_finite() {
                let _ = write!(out, "{number}");
            } else {
                out.push_str("null");
            }
        }
        Value::Int(number) => {
            let _ = write!(out, "{number}");
        }
        Value::Str(text) => write_string(out, text),
        Value::Array(items) => {
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                write_value(out, item);
            }
            out.push(']');
        }
        Value::Object(map) => {
            out.push('{');
            for (index, (key, item)) in map.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                write_string(out, key);
                out.push(':');
                write_value(out, item);
            }
            out.push('}');
        }
    }
}

fn write_pretty(out: &mut String, value: &Value, depth: usize) {
    let pad = |out: &mut String, depth: usize| {
        for _ in 0..depth {
            out.push_str("  ");
        }
    };
    match value {
        Value::Array(items) if !items.is_empty() => {
            out.push_str("[\n");
            for (index, item) in items.iter().enumerate() {
                pad(out, depth + 1);
                write_pretty(out, item, depth + 1);
                if index + 1 < items.len() {
                    out.push(',');
                }
                out.push('\n');
            }
            pad(out, depth);
            out.push(']');
        }
        Value::Object(map) if !map.is_empty() => {
            out.push_str("{\n");
            for (index, (key, item)) in map.iter().enumerate() {
                pad(out, depth + 1);
                write_string(out, key);
                out.push_str(": ");
                write_pretty(out, item, depth + 1);
                if index + 1 < map.len() {
                    out.push(',');
                }
                out.push('\n');
            }
            pad(out, depth);
            out.push('}');
        }
        other => write_value(out, other),
    }
}

fn write_string(out: &mut String, text: &str) {
    out.push('"');
    for character in text.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// Parse one JSON document.
///
/// # Errors
///
/// A message naming the byte offset of the first syntax error.
pub fn parse(text: &str) -> Result<Value, String> {
    let bytes = text.as_bytes();
    let mut cursor = 0usize;
    let value = parse_value(bytes, &mut cursor)?;
    skip_ws(bytes, &mut cursor);
    if cursor != bytes.len() {
        return Err(format!("trailing data at byte {cursor}"));
    }
    Ok(value)
}

fn skip_ws(bytes: &[u8], cursor: &mut usize) {
    while *cursor < bytes.len() && matches!(bytes[*cursor], b' ' | b'\n' | b'\r' | b'\t') {
        *cursor += 1;
    }
}

fn parse_value(bytes: &[u8], cursor: &mut usize) -> Result<Value, String> {
    skip_ws(bytes, cursor);
    let Some(&byte) = bytes.get(*cursor) else {
        return Err("unexpected end of input".into());
    };
    match byte {
        b'n' => expect(bytes, cursor, "null").map(|()| Value::Null),
        b't' => expect(bytes, cursor, "true").map(|()| Value::Bool(true)),
        b'f' => expect(bytes, cursor, "false").map(|()| Value::Bool(false)),
        b'"' => parse_string(bytes, cursor).map(Value::Str),
        b'[' => parse_array(bytes, cursor),
        b'{' => parse_object(bytes, cursor),
        _ => parse_number(bytes, cursor),
    }
}

fn expect(bytes: &[u8], cursor: &mut usize, literal: &str) -> Result<(), String> {
    if bytes[*cursor..].starts_with(literal.as_bytes()) {
        *cursor += literal.len();
        Ok(())
    } else {
        Err(format!("expected {literal} at byte {cursor}"))
    }
}

fn parse_string(bytes: &[u8], cursor: &mut usize) -> Result<String, String> {
    *cursor += 1;
    let mut out = String::new();
    loop {
        let Some(&byte) = bytes.get(*cursor) else {
            return Err("unterminated string".into());
        };
        *cursor += 1;
        match byte {
            b'"' => return Ok(out),
            b'\\' => {
                let Some(&escape) = bytes.get(*cursor) else {
                    return Err("unterminated escape".into());
                };
                *cursor += 1;
                match escape {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\u{8}'),
                    b'f' => out.push('\u{c}'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let hex = bytes
                            .get(*cursor..*cursor + 4)
                            .ok_or_else(|| "short \\u escape".to_string())?;
                        let code = u32::from_str_radix(
                            std::str::from_utf8(hex).map_err(|e| e.to_string())?,
                            16,
                        )
                        .map_err(|e| e.to_string())?;
                        *cursor += 4;
                        out.push(char::from_u32(code).unwrap_or('\u{fffd}'));
                    }
                    other => return Err(format!("bad escape {other}")),
                }
            }
            other => out.push(other as char),
        }
    }
}

fn parse_array(bytes: &[u8], cursor: &mut usize) -> Result<Value, String> {
    *cursor += 1;
    let mut items = Vec::new();
    skip_ws(bytes, cursor);
    if bytes.get(*cursor) == Some(&b']') {
        *cursor += 1;
        return Ok(Value::Array(items));
    }
    loop {
        items.push(parse_value(bytes, cursor)?);
        skip_ws(bytes, cursor);
        match bytes.get(*cursor) {
            Some(b',') => *cursor += 1,
            Some(b']') => {
                *cursor += 1;
                return Ok(Value::Array(items));
            }
            _ => return Err(format!("expected , or ] at byte {cursor}")),
        }
    }
}

fn parse_object(bytes: &[u8], cursor: &mut usize) -> Result<Value, String> {
    *cursor += 1;
    let mut map = BTreeMap::new();
    skip_ws(bytes, cursor);
    if bytes.get(*cursor) == Some(&b'}') {
        *cursor += 1;
        return Ok(Value::Object(map));
    }
    loop {
        skip_ws(bytes, cursor);
        if bytes.get(*cursor) != Some(&b'"') {
            return Err(format!("expected key at byte {cursor}"));
        }
        let key = parse_string(bytes, cursor)?;
        skip_ws(bytes, cursor);
        if bytes.get(*cursor) != Some(&b':') {
            return Err(format!("expected : at byte {cursor}"));
        }
        *cursor += 1;
        let value = parse_value(bytes, cursor)?;
        map.insert(key, value);
        skip_ws(bytes, cursor);
        match bytes.get(*cursor) {
            Some(b',') => *cursor += 1,
            Some(b'}') => {
                *cursor += 1;
                return Ok(Value::Object(map));
            }
            _ => return Err(format!("expected , or }} at byte {cursor}")),
        }
    }
}

fn parse_number(bytes: &[u8], cursor: &mut usize) -> Result<Value, String> {
    let start = *cursor;
    if bytes.get(*cursor) == Some(&b'-') {
        *cursor += 1;
    }
    while *cursor < bytes.len()
        && matches!(bytes[*cursor], b'0'..=b'9' | b'.' | b'e' | b'E' | b'+' | b'-')
    {
        *cursor += 1;
    }
    let text = std::str::from_utf8(&bytes[start..*cursor]).map_err(|e| e.to_string())?;
    if text.is_empty() {
        return Err(format!("expected value at byte {start}"));
    }
    if !text.contains(['.', 'e', 'E']) {
        if let Ok(integer) = text.parse::<i64>() {
            return Ok(Value::Int(integer));
        }
    }
    text.parse::<f64>()
        .map(Value::Number)
        .map_err(|e| format!("bad number {text}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::{Value, parse};

    #[test]
    fn round_trips_nested_documents() {
        let text = r#"{"a":[1,2.5,"x",true,null],"b":{"c":-3}}"#;
        let value = parse(text).expect("parse");
        assert_eq!(value.to_json(), text);
    }
}
