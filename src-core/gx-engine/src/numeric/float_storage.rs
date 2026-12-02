//! Exact storage widening without arithmetic or signaling-NaN quieting.

/// Expand binary32 bits into binary64 bits, preserving every NaN payload bit.
pub fn widen_single(bits: u32) -> u64 {
    let sign = u64::from(bits & 0x80000000) << 32;
    let exponent = (bits >> 23) & 255;
    let fraction = bits & 0x7fffff;
    if exponent == 255 {
        sign | 0x7ff0000000000000 | (u64::from(fraction) << 29)
    } else if exponent != 0 {
        sign | (u64::from(exponent + 896) << 52) | (u64::from(fraction) << 29)
    } else if fraction == 0 {
        sign
    } else {
        let shift = fraction.leading_zeros() - 8;
        sign | (u64::from(897 - shift) << 52)
            | ((u64::from(fraction) << (shift + 29)) & 0xfffffffffffff)
    }
}

/// Expand binary16 storage to binary64 through the exact shared binary32 codec.
pub fn widen_half(bits: u16) -> u64 {
    widen_single(super::half_storage::expand(bits))
}

/// NumPy's single-to-double cast quiets signaling NaNs and reports invalid.
/// Half storage widening instead preserves the signaling bit without an event.
pub fn cast_single(value: f32) -> super::diagnostics::Outcome {
    use super::diagnostics::{self, ErrorFlags, Outcome};
    let bits = widen_single(value.to_bits());
    let signaling = diagnostics::signaling(f64::from_bits(bits));
    Outcome {
        value: f64::from_bits(if signaling {
            bits | (1_u64 << 51)
        } else {
            bits
        }),
        flags: if signaling {
            ErrorFlags::INVALID
        } else {
            ErrorFlags::NONE
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn widening_preserves_finite_values_and_nan_payload_bits() {
        for exponent in 0..255_u32 {
            for fraction in [0, 1, 0x3fffff, 0x400000, 0x7fffff] {
                for sign in [0, 0x80000000] {
                    let bits = sign | (exponent << 23) | fraction;
                    assert_eq!(
                        widen_single(bits),
                        f64::from(f32::from_bits(bits)).to_bits()
                    );
                }
            }
        }
        assert_eq!(widen_single(0x7f800001), 0x7ff0000020000000);
        assert_eq!(widen_single(0xffc01234), 0xfff8024680000000);
        for bits in 0..=u16::MAX {
            if bits & 0x7c00 != 0x7c00 {
                assert_eq!(
                    widen_half(bits),
                    super::super::Float16::from_bits(bits).to_f64().to_bits()
                );
            }
        }
    }
}
