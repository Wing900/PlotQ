//! Integer transform-result arithmetic before floating margin promotion.

/// NumPy integer storage precision, supplied as declaration metadata.
#[derive(Clone, Copy, Debug)]
pub struct IntegerPrecision {
    bits: u32,
    signed: bool,
}
impl IntegerPrecision {
    /// Construct a supported NumPy storage width before performing arithmetic.
    pub fn new(bits: u32, signed: bool) -> Option<Self> {
        matches!(bits, 8 | 16 | 32 | 64).then_some(Self { bits, signed })
    }
    /// Wrap a mathematical intermediate using the declared integer storage.
    pub fn wrap(self, value: i128) -> i128 {
        let modulus = 1_i128 << self.bits;
        let value = value.rem_euclid(modulus);
        if self.signed && value >= modulus / 2 {
            value - modulus
        } else {
            value
        }
    }
    /// Subtract endpoints before conversion to a floating margin dtype.
    pub fn difference(self, limits: [i128; 2]) -> i128 {
        self.wrap(limits[1].wrapping_sub(limits[0]))
    }
    /// Whether a weak Python integer can be represented without conversion overflow.
    pub fn contains(self, value: i128) -> bool {
        self.wrap(value) == value
    }
}

/// Entire integer operation when the margin keeps integer arithmetic.
pub fn integer_margin(
    limits: [i128; 2],
    margin: i128,
    input: IntegerPrecision,
    arithmetic: IntegerPrecision,
) -> [i128; 2] {
    let difference = input.difference(limits);
    let delta = arithmetic.wrap(difference.wrapping_mul(arithmetic.wrap(margin)));
    [
        arithmetic.wrap(limits[0].wrapping_sub(delta)),
        arithmetic.wrap(limits[1].wrapping_add(delta)),
    ]
}

/// Exact subtraction for Python integer scalar declarations within the bridge range.
pub fn python_difference(limits: [i128; 2]) -> Option<i128> {
    limits[1].checked_sub(limits[0])
}

/// Python integer scalar arithmetic, without NumPy storage-width wrapping.
pub fn python_integer_margin(limits: [i128; 2], margin: i128) -> Option<[i128; 2]> {
    let delta = python_difference(limits)?.checked_mul(margin)?;
    Some([limits[0].checked_sub(delta)?, limits[1].checked_add(delta)?])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn storage_declarations_reject_invalid_shift_widths() {
        for bits in [0, 1, 7, 65, 127, 128, u32::MAX] {
            assert!(IntegerPrecision::new(bits, true).is_none());
        }
        for bits in [8, 16, 32, 64] {
            assert!(IntegerPrecision::new(bits, false).is_some());
        }
    }

    #[test]
    fn wide_inputs_preserve_modular_arithmetic_without_intermediate_panics() {
        let signed = IntegerPrecision::new(64, true).unwrap();
        assert_eq!(
            integer_margin(
                [i128::from(i64::MIN), i128::from(i64::MAX)],
                1,
                signed,
                signed
            ),
            [i128::from(i64::MIN) + 1, i128::from(i64::MAX) - 1]
        );
        assert_eq!(
            integer_margin([i128::MIN, i128::MAX], 1, signed, signed),
            [1, -2]
        );
        assert_eq!(signed.difference([i128::MIN, i128::MAX]), -1);
    }
}
