//! Native numeric format specifications shared by percent and brace templates.
use super::{AxisError, NumericLocale, TemplateError, TemplateErrorKind as Kind};

fn invalid() -> TemplateError {
    TemplateError::new(Kind::Value, "invalid numeric format specification")
}
fn trim(mut s: String) -> String {
    if s.contains('.') {
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
    }
    s
}
fn exponent(s: String, uppercase: bool) -> String {
    let Some((mantissa, e)) = s.split_once('e') else {
        return if uppercase { s.to_uppercase() } else { s };
    };
    let e = e.parse::<i32>().unwrap_or(0);
    format!("{mantissa}{}{e:+03}", if uppercase { 'E' } else { 'e' })
}
fn general(
    x: f64,
    precision: usize,
    alternative: bool,
    uppercase: bool,
    default_kind: bool,
) -> String {
    let precision = precision.max(1);
    let scientific = format!("{:.*e}", precision - 1, x);
    let (mantissa, e) = scientific.split_once('e').unwrap_or((&scientific, "0"));
    let e = e.parse::<i32>().unwrap_or(0);
    if e < -4 || e >= precision as i32 - i32::from(default_kind) {
        let mantissa = if alternative {
            if precision == 1 {
                format!("{mantissa}.")
            } else {
                mantissa.to_owned()
            }
        } else {
            trim(mantissa.to_owned())
        };
        format!("{mantissa}{}{e:+03}", if uppercase { 'E' } else { 'e' })
    } else {
        let decimals = (precision as i32 - 1 - e).max(0) as usize;
        let fixed = format!("{x:.decimals$}");
        if alternative {
            if decimals == 0 {
                format!("{fixed}.")
            } else {
                fixed
            }
        } else {
            trim(fixed)
        }
    }
}
/// Python-compatible shortest representation of a float input.
pub fn float_repr(x: f64) -> String {
    if x.is_nan() {
        return "nan".into();
    }
    if x.is_infinite() {
        return if x.is_sign_negative() { "-inf" } else { "inf" }.into();
    }
    if x == 0.0 {
        return if x.is_sign_negative() { "-0.0" } else { "0.0" }.into();
    }
    if x.abs() < 1e-4 || x.abs() >= 1e16 {
        exponent(format!("{x:e}"), false)
    } else {
        let s = x.to_string();
        if s.contains('.') { s } else { format!("{s}.0") }
    }
}

fn typed_repr(x: f64, prefix: &str) -> String {
    let (digits, threshold) = match prefix {
        "np.float16" => (5, 1e3),
        "np.float32" => (9, 1e6),
        _ => return float_repr(x),
    };
    if !x.is_finite() || x == 0.0 {
        return float_repr(x);
    }
    let mut chosen = (digits, x);
    for p in 1..=digits {
        let rounded = general(x, p, false, false, false)
            .parse::<f64>()
            .unwrap_or(x);
        let step = 10.0_f64.powf(x.abs().log10().floor() - p as f64 + 1.0);
        let mut matching: Vec<f64> = [rounded, rounded - step, rounded + step]
            .into_iter()
            .filter_map(|v| {
                let candidate = general(v, p, false, false, false).parse::<f64>().ok()?;
                let same = if digits == 5 {
                    half::f16::from_f64(candidate).to_bits() == half::f16::from_f64(x).to_bits()
                } else {
                    (candidate as f32).to_bits() == (x as f32).to_bits()
                };
                same.then_some(candidate)
            })
            .collect();
        matching.sort_by(|a, b| (a - x).abs().total_cmp(&(b - x).abs()));
        if let Some(&candidate) = matching.first() {
            chosen = (p, candidate);
            break;
        }
    }
    let (precision, rounded) = chosen;
    let scientific = format!("{:.*e}", precision - 1, rounded);
    if x.abs() < 1e-4 || x.abs() >= threshold {
        let (mantissa, e) = scientific.split_once('e').unwrap_or((&scientific, "0"));
        let e = e.parse::<i32>().unwrap_or(0);
        format!("{}e{e:+03}", trim(mantissa.to_owned()))
    } else {
        let e = scientific
            .split_once('e')
            .and_then(|(_, e)| e.parse::<i32>().ok())
            .unwrap_or(0);
        let decimals = (precision as i32 - 1 - e).max(0) as usize;
        let mut fixed = trim(format!("{rounded:.decimals$}"));
        if !fixed.contains('.') {
            fixed.push_str(".0");
        }
        fixed
    }
}

#[derive(Clone, Debug)]
struct Spec {
    fill: char,
    align: char,
    sign: char,
    negative_zero: bool,
    alternative: bool,
    zero: bool,
    width: usize,
    group: Option<char>,
    precision: Option<usize>,
    kind: char,
}
impl Spec {
    fn parse(text: &str) -> Result<Self, TemplateError> {
        let c: Vec<_> = text.chars().collect();
        let mut i = 0;
        let mut s = Self {
            fill: ' ',
            align: '>',
            sign: '-',
            negative_zero: false,
            alternative: false,
            zero: false,
            width: 0,
            group: None,
            precision: None,
            kind: '\0',
        };
        if c.len() > 1 && "<>=^".contains(c[1]) {
            s.fill = c[0];
            s.align = c[1];
            i = 2;
        } else if c.first().is_some_and(|x| "<>=^".contains(*x)) {
            s.align = c[0];
            i = 1;
        }
        if c.get(i).is_some_and(|x| "+- ".contains(*x)) {
            s.sign = c[i];
            i += 1;
        }
        if c.get(i) == Some(&'z') {
            s.negative_zero = true;
            i += 1;
        }
        if c.get(i) == Some(&'#') {
            s.alternative = true;
            i += 1;
        }
        if c.get(i) == Some(&'0') {
            s.zero = true;
            if s.fill == ' ' {
                s.fill = '0';
                if s.align == '>' {
                    s.align = '=';
                }
            }
            i += 1;
        }
        let start = i;
        while c.get(i).is_some_and(char::is_ascii_digit) {
            i += 1;
        }
        if i > start {
            s.width = c[start..i]
                .iter()
                .collect::<String>()
                .parse()
                .map_err(|_| invalid())?;
        }
        if c.get(i).is_some_and(|x| ",_".contains(*x)) {
            s.group = Some(c[i]);
            i += 1;
        }
        if c.get(i) == Some(&'.') {
            i += 1;
            let start = i;
            while c.get(i).is_some_and(char::is_ascii_digit) {
                i += 1;
            }
            if start == i {
                return Err(TemplateError::new(
                    Kind::Value,
                    "Format specifier missing precision",
                ));
            }
            s.precision = Some(
                c[start..i]
                    .iter()
                    .collect::<String>()
                    .parse()
                    .map_err(|_| invalid())?,
            );
        }
        if let Some(kind) = c.get(i) {
            s.kind = *kind;
            i += 1;
        }
        if i != c.len() {
            return Err(invalid());
        }
        Ok(s)
    }
    fn pad(&self, body: String, sign: &str, prefix: &str) -> Result<String, TemplateError> {
        let length = body.chars().count() + sign.chars().count() + prefix.chars().count();
        let count = self.width.saturating_sub(length);
        let mut padding = String::new();
        padding
            .try_reserve(
                count
                    .checked_mul(self.fill.len_utf8())
                    .ok_or_else(invalid)?,
            )
            .map_err(|_| AxisError::Allocation {
                operation: "formatted label padding",
            })?;
        padding.extend(std::iter::repeat_n(self.fill, count));
        Ok(match self.align {
            '<' => format!("{sign}{prefix}{body}{padding}"),
            '=' => format!("{sign}{prefix}{padding}{body}"),
            '^' => {
                let left = count / 2 * self.fill.len_utf8();
                format!(
                    "{}{sign}{prefix}{body}{}",
                    &padding[..left],
                    &padding[left..]
                )
            }
            _ => format!("{padding}{sign}{prefix}{body}"),
        })
    }
}
fn grouped(text: &str, separator: char, size: usize) -> String {
    let boundary = text.find(['.', 'e', 'E', '%']).unwrap_or(text.len());
    let integer = &text[..boundary];
    let mut out = String::new();
    for (i, c) in integer.chars().enumerate() {
        if i > 0 && (integer.len() - i).is_multiple_of(size) {
            out.push(separator);
        }
        out.push(c);
    }
    out.push_str(&text[boundary..]);
    out
}
/// Format a float or an integer position using Python's numeric mini-language.
pub fn format_number(
    value: f64,
    integer: Option<i128>,
    specification: &str,
) -> Result<String, TemplateError> {
    format_number_locale(value, integer, specification, None)
}
fn format_number_locale(
    value: f64,
    integer: Option<i128>,
    specification: &str,
    locale: Option<&NumericLocale<'_>>,
) -> Result<String, TemplateError> {
    let spec = Spec::parse(specification)?;
    if spec.kind == 'n' {
        if let Some(group) = spec.group {
            return Err(TemplateError::new(
                Kind::Value,
                format!("Cannot specify '{group}' with 'n'."),
            ));
        }
        if integer.is_some() && spec.precision.is_some() {
            return Err(TemplateError::new(
                Kind::Value,
                "Precision not allowed in integer format specifier",
            ));
        }
        if integer.is_some() && spec.negative_zero {
            return Err(TemplateError::new(
                Kind::Value,
                "Negative zero coercion (z) not allowed in integer format specifier",
            ));
        }
    }
    let mut negative = integer.map_or_else(|| value.is_sign_negative(), |n| n < 0);
    let magnitude = value.abs();
    let mut prefix = "";
    let mut body = match spec.kind {
        'b' | 'o' | 'x' | 'X' | 'd' | 'c' if integer.is_some() => {
            if spec.precision.is_some() || spec.negative_zero {
                return Err(invalid());
            }
            let n = integer.ok_or_else(invalid)?.unsigned_abs();
            if spec.alternative {
                prefix = match spec.kind {
                    'b' => "0b",
                    'o' => "0o",
                    'x' => "0x",
                    'X' => "0X",
                    _ => "",
                };
            }
            match spec.kind {
                'b' => format!("{n:b}"),
                'o' => format!("{n:o}"),
                'x' => format!("{n:x}"),
                'X' => format!("{n:X}"),
                'c' => char::from_u32(n.try_into().map_err(|_| invalid())?)
                    .ok_or_else(invalid)?
                    .to_string(),
                _ => n.to_string(),
            }
        }
        '\0' if integer.is_some() && spec.precision.is_none() => {
            integer.ok_or_else(invalid)?.unsigned_abs().to_string()
        }
        'f' | 'F' | '%' => {
            let n = if spec.kind == '%' {
                magnitude * 100.0
            } else {
                magnitude
            };
            let p = spec.precision.unwrap_or(6);
            let mut s = format!("{n:.p$}");
            if spec.alternative && p == 0 {
                s.push('.');
            }
            if spec.kind == '%' {
                s.push('%');
            }
            if spec.kind == 'F' {
                s.make_ascii_uppercase();
            }
            s
        }
        'e' | 'E' => {
            let p = spec.precision.unwrap_or(6);
            let s = format!("{magnitude:.p$e}");
            let s = if spec.alternative && p == 0 {
                s.replacen('e', ".e", 1)
            } else {
                s
            };
            exponent(s, spec.kind == 'E')
        }
        'n' if integer.is_some() => integer.ok_or_else(invalid)?.unsigned_abs().to_string(),
        'n' if !magnitude.is_finite() => if magnitude.is_nan() { "nan" } else { "inf" }.to_owned(),
        'g' | 'G' | 'n' => general(
            magnitude,
            spec.precision.unwrap_or(6),
            spec.alternative,
            spec.kind == 'G',
            false,
        ),
        '\0' => match spec.precision {
            None => float_repr(magnitude),
            Some(p) => {
                let mut s = general(magnitude, p, spec.alternative, false, true);
                if !s.contains(['.', 'e']) {
                    s.push_str(".0");
                }
                s
            }
        },
        _ => return Err(invalid()),
    };
    if magnitude.is_nan() {
        negative = false;
    }
    if spec.negative_zero && body.chars().all(|c| "0.%eE+-".contains(c)) {
        negative = false;
    }
    let sign = if negative {
        "-"
    } else {
        match spec.sign {
            '+' => "+",
            ' ' => " ",
            _ => "",
        }
    };
    if let Some(separator) = spec.group {
        let base = matches!(spec.kind, 'b' | 'o' | 'x' | 'X');
        if base && separator == ',' {
            return Err(invalid());
        }
        if spec.zero && spec.align == '=' {
            let width = spec.width.saturating_sub(sign.len() + prefix.len());
            while grouped(&body, separator, if base { 4 } else { 3 }).len() < width {
                body.insert(0, '0');
            }
        }
        body = grouped(&body, separator, if base { 4 } else { 3 });
    }
    if spec.kind == 'n'
        && let Some(locale) = locale
    {
        let zero_width = if spec.fill == '0' && spec.align == '=' {
            spec.width.saturating_sub(sign.chars().count())
        } else {
            0
        };
        body = locale.numeric_body(&body, zero_width)?;
    }
    spec.pad(body, sign, prefix)
}

#[cfg(test)]
mod integer_sign_tests {
    use super::format_number;

    #[test]
    fn implicit_integer_presentation_matches_python() {
        for &(value, specification, expected) in include!("integer_format_reference.rs") {
            assert_eq!(
                format_number(value as f64, Some(value), specification).unwrap(),
                expected,
                "value={value}, specification={specification:?}"
            );
        }
    }
}

fn string_format(text: &str, specification: &str) -> Result<String, TemplateError> {
    let mut spec = Spec::parse(specification)?;
    if !matches!(spec.kind, '\0' | 's')
        || spec.sign != '-'
        || spec.alternative
        || spec.negative_zero
        || spec.align == '='
        || spec.group.is_some()
    {
        return Err(invalid());
    }
    // Strings default to left alignment, including with a zero fill flag.
    if !specification.contains(['<', '>', '^']) {
        spec.align = '<';
    }
    let text = match spec.precision {
        Some(p) => text.chars().take(p).collect(),
        None => text.to_owned(),
    };
    spec.pad(text, "", "")
}
/// Render a StrMethodFormatter template using numeric x and integer pos inputs.
pub fn brace_template(
    template: &str,
    x: f64,
    pos: usize,
    repr_prefix: &str,
    input_integer: Option<i128>,
    unicode_minus: bool,
) -> Result<String, TemplateError> {
    brace_template_context(
        template,
        &TemplateContext {
            x,
            pos,
            repr_prefix,
            integer: input_integer,
            unicode_minus,
            locale: None,
        },
    )
}
/// Inputs shared by nested fields in a standard numeric template.
pub struct TemplateContext<'a> {
    /// Numeric x value.
    pub x: f64,
    /// Integer position supplied by the formatter caller.
    pub pos: usize,
    /// Typed NumPy scalar representation prefix, or empty for Python scalars.
    pub repr_prefix: &'a str,
    /// Exact integer x input when applicable.
    pub integer: Option<i128>,
    /// Apply unicode minus to field output.
    pub unicode_minus: bool,
    /// Explicit process-locale snapshot used only by numeric n fields.
    pub locale: Option<NumericLocale<'a>>,
}
/// Render a template using a frozen numeric and locale declaration.
pub fn brace_template_context(
    template: &str,
    context: &TemplateContext<'_>,
) -> Result<String, TemplateError> {
    brace_level(template, context, 0)
}
fn brace_level(
    template: &str,
    context: &TemplateContext<'_>,
    depth: usize,
) -> Result<String, TemplateError> {
    let TemplateContext {
        x,
        pos,
        repr_prefix,
        integer: input_integer,
        unicode_minus,
        ..
    } = *context;
    if depth > 2 {
        return Err(TemplateError::new(
            Kind::Value,
            "Max string recursion exceeded",
        ));
    }
    let mut out = String::new();
    let mut chars = template.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '{' {
            if chars.peek() == Some(&'{') {
                chars.next();
                out.push('{');
                continue;
            }
            let mut field = String::new();
            let mut nested = 0;
            let mut closed = false;
            for c in chars.by_ref() {
                if c == '}' && nested == 0 {
                    closed = true;
                    break;
                }
                if c == '{' {
                    nested += 1;
                } else if c == '}' {
                    nested -= 1;
                }
                field.push(c);
            }
            if !closed {
                return Err(TemplateError::new(
                    Kind::Value,
                    "expected '}' before end of string",
                ));
            }
            let (name, spec) = field.split_once(':').unwrap_or((&field, ""));
            let (name, conversion) = name
                .split_once('!')
                .map_or((name, None), |(a, b)| (a, Some(b)));
            let (root, attribute) = name.split_once('.').unwrap_or((name, ""));
            let (mut number, mut integer) = match root {
                "x" => (x, input_integer),
                "pos" => (pos as f64, Some(pos as i128)),
                name if name.is_empty() || name.chars().all(|c| c.is_ascii_digit()) => {
                    return Err(TemplateError::new(
                        Kind::Index,
                        format!(
                            "Replacement index {} out of range for positional args tuple",
                            if name.is_empty() { "0" } else { name }
                        ),
                    ));
                }
                name if name.starts_with("x[") || name.starts_with("pos[") => {
                    return Err(TemplateError::new(
                        Kind::Type,
                        format!(
                            "'{}' object is not subscriptable",
                            if name.starts_with("pos") || input_integer.is_some() {
                                "int"
                            } else {
                                "float"
                            }
                        ),
                    ));
                }
                _ => return Err(TemplateError::new(Kind::Key, root)),
            };
            match attribute {
                "" | "real" => {}
                "imag" => {
                    number = 0.0;
                    integer = integer.map(|_| 0);
                }
                "numerator" if integer.is_some() => {}
                "denominator" if integer.is_some() => {
                    number = 1.0;
                    integer = Some(1);
                }
                _ => {
                    return Err(TemplateError::new(
                        Kind::Attribute,
                        format!(
                            "'{}' object has no attribute '{}'",
                            if integer.is_some() { "int" } else { "float" },
                            attribute
                        ),
                    ));
                }
            }
            let spec = brace_level(spec, context, depth + 1)?;
            let rendered = if let Some(conversion) = conversion {
                if conversion.chars().count() != 1 {
                    return Err(TemplateError::new(
                        Kind::Value,
                        "expected ':' after conversion specifier",
                    ));
                }
                if !matches!(conversion, "s" | "r" | "a") {
                    return Err(TemplateError::new(
                        Kind::Value,
                        format!("Unknown conversion specifier {conversion}"),
                    ));
                }
                let raw =
                    integer.map_or_else(|| typed_repr(number, repr_prefix), |n| n.to_string());
                let raw = if root == "x" && conversion != "s" && !repr_prefix.is_empty() {
                    format!("{repr_prefix}({raw})")
                } else {
                    raw
                };
                string_format(&raw, &spec)?
            } else {
                format_number_locale(number, integer, &spec, context.locale.as_ref())?
            };
            out.push_str(&if unicode_minus {
                rendered.replace('-', "−")
            } else {
                rendered
            });
        } else if c == '}' {
            if chars.next() != Some('}') {
                return Err(TemplateError::new(
                    Kind::Value,
                    "Single '}' encountered in format string",
                ));
            }
            out.push('}');
        } else {
            out.push(c);
        }
    }
    Ok(out)
}
/// Render an old-style percent template with its single floating-point argument.
pub fn percent_template(
    template: &str,
    x: f64,
    repr_prefix: &str,
    input_integer: Option<i128>,
) -> Result<String, TemplateError> {
    let mut out = String::new();
    let mut used = false;
    let mut chars = template.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        if chars.peek() == Some(&'%') {
            chars.next();
            out.push('%');
            continue;
        }
        if used {
            return Err(TemplateError::new(
                Kind::Type,
                "not enough arguments for format string",
            ));
        }
        used = true;
        let mut flags = String::new();
        while chars.peek().is_some_and(|c| "#0- +".contains(*c)) {
            flags.push(chars.next().ok_or_else(invalid)?);
        }
        let mut width = String::new();
        while chars.peek().is_some_and(char::is_ascii_digit) {
            width.push(chars.next().ok_or_else(invalid)?);
        }
        let mut precision = String::new();
        if chars.peek() == Some(&'.') {
            chars.next();
            while chars.peek().is_some_and(char::is_ascii_digit) {
                precision.push(chars.next().ok_or_else(invalid)?);
            }
            if precision.is_empty() {
                precision.push('0');
            }
        } else {
            precision = String::from("none");
        }
        if chars.peek().is_some_and(|c| "hlL".contains(*c)) {
            chars.next();
        }
        let kind = chars
            .next()
            .ok_or_else(|| TemplateError::new(Kind::Value, "incomplete format"))?;
        if kind == '*' {
            return Err(TemplateError::new(
                Kind::Type,
                if input_integer.is_some() {
                    "not enough arguments for format string"
                } else {
                    "* wants int"
                },
            ));
        }
        if kind == '(' {
            return Err(TemplateError::new(Kind::Type, "format requires a mapping"));
        }
        let left = flags.contains('-');
        let sign = if flags.contains('+') {
            "+"
        } else if flags.contains(' ') {
            " "
        } else {
            ""
        };
        let alternative = if flags.contains('#') { "#" } else { "" };
        let zero = if flags.contains('0') && !left {
            "0"
        } else {
            ""
        };
        let align = if left { "<" } else { "" };
        let p = if precision == "none" {
            String::new()
        } else {
            format!(".{precision}")
        };
        let rendered = match kind {
            's' | 'r' | 'a' => {
                let raw =
                    input_integer.map_or_else(|| typed_repr(x, repr_prefix), |n| n.to_string());
                let raw = if kind != 's' && !repr_prefix.is_empty() {
                    format!("{repr_prefix}({raw})")
                } else {
                    raw
                };
                string_format(&raw, &format!("{}{width}{p}", if left { "<" } else { ">" }))?
            }
            'd' | 'i' | 'u' | 'o' | 'x' | 'X' => {
                if !x.is_finite() {
                    return Err(TemplateError::new(
                        if x.is_nan() {
                            Kind::Value
                        } else {
                            Kind::Overflow
                        },
                        if x.is_nan() {
                            "cannot convert float NaN to integer"
                        } else {
                            "cannot convert float infinity to integer"
                        },
                    ));
                }
                let magnitude = if matches!(kind, 'o' | 'x' | 'X') {
                    let n = input_integer.ok_or_else(invalid)?.unsigned_abs();
                    match kind {
                        'o' => format!("{n:o}"),
                        'x' => format!("{n:x}"),
                        _ => format!("{n:X}"),
                    }
                } else {
                    input_integer.map_or_else(
                        || format!("{:.0}", x.abs().trunc()),
                        |n| n.unsigned_abs().to_string(),
                    )
                };
                let digits = if precision == "none" {
                    0
                } else {
                    precision.parse::<usize>().map_err(|_| invalid())?
                };
                let body = format!(
                    "{}{}",
                    "0".repeat(digits.saturating_sub(magnitude.len())),
                    magnitude
                );
                let s = Spec::parse(&format!("{align}{sign}{zero}{width}"))?;
                s.pad(
                    body,
                    if input_integer.map_or_else(|| x.trunc() < 0.0, |n| n < 0) {
                        "-"
                    } else {
                        sign
                    },
                    if flags.contains('#') {
                        match kind {
                            'o' => "0o",
                            'x' => "0x",
                            'X' => "0X",
                            _ => "",
                        }
                    } else {
                        ""
                    },
                )?
            }
            'c' => {
                let n = input_integer.ok_or_else(invalid)?;
                let text = char::from_u32(n.try_into().map_err(|_| invalid())?)
                    .ok_or_else(invalid)?
                    .to_string();
                string_format(&text, &format!("{}{width}", if left { "<" } else { ">" }))?
            }
            'f' | 'F' | 'e' | 'E' | 'g' | 'G' => format_number(
                x,
                None,
                &format!("{align}{sign}{alternative}{zero}{width}{p}{kind}"),
            )?,
            _ => {
                return Err(TemplateError::new(
                    Kind::Value,
                    format!(
                        "unsupported format character '{kind}' (0x{:x}) at index {}",
                        u32::from(kind),
                        template.chars().count() - chars.clone().count() - 1
                    ),
                ));
            }
        };
        out.push_str(&rendered);
    }
    if !used {
        return Err(TemplateError::new(
            Kind::Type,
            "not all arguments converted during string formatting",
        ));
    }
    Ok(out)
}
