//! Locale-independent Python-compatible floating-point representations.

pub(crate) fn exponent(s: String, uppercase: bool) -> String {
    let Some((mantissa, e)) = s.split_once('e') else {
        return if uppercase { s.to_uppercase() } else { s };
    };
    let e = e.parse::<i32>().unwrap_or(0);
    format!("{mantissa}{}{e:+03}", if uppercase { 'E' } else { 'e' })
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
