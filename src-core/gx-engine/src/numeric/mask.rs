//! Mask predicates shared by source arithmetic stages.

/// Closed storage predicates shared by frontend validation domains.
#[derive(Clone, Copy)]
pub enum Predicate {
    /// Exclude NaN and infinities.
    Finite,
    /// Finite, strictly positive values.
    Positive,
    /// Finite values greater than or equal to zero.
    Nonnegative,
    /// No ordered value is negative; NaN passes this comparison-only predicate.
    NotNegative,
    /// Finite values in the closed unit interval.
    Unit,
    /// Numeric zero, including either floating zero sign.
    Zero,
    /// Numeric truth, including nonzero nonfinite values.
    Truth,
}
impl Predicate {
    /// Evaluate floating storage without generating floating exceptions.
    pub fn float(self, value: f64) -> bool {
        let bits = value.to_bits();
        let magnitude = bits & 0x7fff_ffff_ffff_ffff;
        let finite = magnitude < 0x7ff0_0000_0000_0000;
        let nonnegative = bits >> 63 == 0 || magnitude == 0;
        match self {
            Self::Finite => finite,
            Self::Positive => super::float_storage::is_positive_finite_storage(value),
            Self::Nonnegative => finite && nonnegative,
            Self::NotNegative => magnitude > 0x7ff0_0000_0000_0000 || nonnegative,
            Self::Unit => nonnegative && magnitude <= 1_f64.to_bits(),
            Self::Zero => magnitude == 0,
            Self::Truth => magnitude != 0,
        }
    }
    /// Evaluate an exact integer without floating conversion or narrowing.
    pub fn integer(self, value: i128) -> bool {
        match self {
            Self::Finite => true,
            Self::Positive => value > 0,
            Self::Nonnegative => value >= 0,
            Self::NotNegative => value >= 0,
            Self::Unit => (0..=1).contains(&value),
            Self::Zero => value == 0,
            Self::Truth => value != 0,
        }
    }
}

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
