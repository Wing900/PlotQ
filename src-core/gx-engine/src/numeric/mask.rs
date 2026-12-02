//! Mask predicates shared by source arithmetic stages.

/// Source safe-division domain, with absolute operands prepared at source dtype.
/// The source operation suppresses all floating errors for this predicate.
pub fn division_domain(result: f64, numerator_absolute: f64, denominator_absolute: f64) -> bool {
    !result.is_finite() || numerator_absolute * f64::MIN_POSITIVE >= denominator_absolute
}

/// Signed integer absolute value keeps source-width two's-complement wrapping.
pub fn integer_absolute(value: i128, bits: u32, signed: bool) -> i128 {
    if signed && (1..=64).contains(&bits) && value == -(1_i128 << (bits - 1)) {
        value
    } else {
        value.wrapping_abs()
    }
}

#[cfg(test)]
mod tests {
    use super::{division_domain, integer_absolute};

    #[test]
    fn integer_minimum_preserves_source_domain_at_finite_quotient() {
        let numerator = i128::from(i64::MIN);
        let absolute = integer_absolute(numerator, 64, true) as f64;
        let denominator = 1e-289;
        let quotient = numerator as f64 / denominator;
        assert!(quotient.is_finite());
        assert!(!division_domain(quotient, absolute, denominator));
        assert!(division_domain(quotient, absolute.abs(), denominator));
        assert_eq!(integer_absolute(i128::MIN, 128, true), i128::MIN);
    }
}
