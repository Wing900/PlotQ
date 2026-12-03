//! Exact storage widening without arithmetic or signaling-NaN quieting.

/// Classify NaN storage without touching the caller's floating status.
pub fn is_nan_storage(value: f64) -> bool {
    value.to_bits() & 0x7fff_ffff_ffff_ffff > 0x7ff0_0000_0000_0000
}

/// Recognize a signaling NaN without quieting it or changing floating status.
pub fn is_signaling_nan_storage(value: f64) -> bool {
    is_nan_storage(value) && value.to_bits() & (1_u64 << 51) == 0
}

/// Strict positive finite classification, including subnormals and both zeros,
/// without floating arithmetic or signaling-NaN quieting.
pub fn is_positive_finite_storage(value: f64) -> bool {
    let bits = value.to_bits();
    bits > 0 && bits < 0x7ff0_0000_0000_0000
}

/// Preserve the first source-priority NaN's sign/payload and set its quiet bit.
/// Operand order is declared by the consuming instruction/ufunc, not inferred.
pub fn propagate_nan(value: f64, operands: &[f64]) -> f64 {
    operands
        .iter()
        .copied()
        .find(|v| is_nan_storage(*v))
        .map_or(value, |v| f64::from_bits(v.to_bits() | (1_u64 << 51)))
}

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
    cast_widened_single(f64::from_bits(widen_single(value.to_bits())))
}

/// Apply single-to-double conversion semantics to an already losslessly widened declaration.
pub fn cast_widened_single(value: f64) -> super::diagnostics::Outcome {
    use super::diagnostics::{self, ErrorFlags, Outcome};
    let bits = value.to_bits();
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

/// Reconstitute binary32 storage previously expanded by [`widen_single`].
///
/// This is a storage inverse, not a numeric narrowing cast. All operations are
/// integer operations, including subnormal recovery under flush-to-zero modes.
pub fn narrow_single_storage(value: f64) -> f32 {
    let bits = value.to_bits();
    let sign = (bits >> 32) as u32 & 0x80000000;
    let exponent = (bits >> 52) & 0x7ff;
    let fraction = bits & 0xfffffffffffff;
    let magnitude = if exponent == 0x7ff {
        0x7f800000
            | if fraction == 0 {
                0
            } else {
                ((fraction >> 29) as u32).max(1)
            }
    } else if exponent > 1150 {
        0x7f800000
    } else if exponent >= 897 {
        (((exponent - 896) as u32) << 23) | (fraction >> 29) as u32
    } else if exponent >= 874 {
        ((fraction | (1_u64 << 52)) >> (926 - exponent)) as u32
    } else {
        0
    };
    f32::from_bits(sign | magnitude)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[cfg(feature = "test-hooks")]
    fn storage_inverse_preserves_environment_for_all_exponent_classes() {
        for mode in 0..8 {
            let status = matplotlib_gx_numeric_runtime::verify_environment(mode, || {
                for exponent in 0..=255_u32 {
                    for fraction in [0, 1, 0x3fffff, 0x400000, 0x7fffff] {
                        for sign in [0, 0x80000000] {
                            let bits = sign | (exponent << 23) | fraction;
                            let restored =
                                narrow_single_storage(f64::from_bits(widen_single(bits)));
                            assert_eq!(restored.to_bits(), bits);
                        }
                    }
                }
            });
            assert_eq!(status, 0, "mode {mode}");
        }
    }

    #[test]
    fn storage_roundtrip_preserves_signaling_bits_until_explicit_cast() {
        for exponent in 0..=255_u32 {
            for fraction in [0, 1, 0x3fffff, 0x400000, 0x7fffff] {
                for sign in [0, 0x80000000] {
                    let bits = sign | (exponent << 23) | fraction;
                    let widened = f64::from_bits(widen_single(bits));
                    assert_eq!(narrow_single_storage(widened).to_bits(), bits);
                    let cast = cast_widened_single(widened);
                    let signaling = exponent == 255 && fraction != 0 && fraction & 0x400000 == 0;
                    assert_eq!(cast.flags.bits(), if signaling { 8 } else { 0 });
                    assert_eq!(
                        cast.value.to_bits(),
                        widened.to_bits() | if signaling { 1_u64 << 51 } else { 0 }
                    );
                }
            }
        }
    }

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
