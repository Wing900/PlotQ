//! Pure-bit binary16 storage conversion, independent of the floating environment.
use super::diagnostics::ErrorFlags;

/// Expand binary16 bits to binary32 bits without quieting signaling NaNs.
pub fn expand(bits: u16) -> u32 {
    let sign = u32::from(bits & 0x8000) << 16;
    let exponent = u32::from((bits >> 10) & 31);
    let fraction = u32::from(bits & 1023);
    if exponent == 31 {
        sign | 0x7f800000 | (fraction << 13)
    } else if exponent != 0 {
        sign | ((exponent + 112) << 23) | (fraction << 13)
    } else if fraction == 0 {
        sign
    } else {
        let shift = fraction.leading_zeros() - 21;
        sign | ((113 - shift) << 23) | ((fraction << (shift + 13)) & 0x7fffff)
    }
}

fn rounded_shift(value: u32, shift: u32) -> (u32, bool) {
    let (rounded, inexact) = rounded_shift_wide(u64::from(value), shift);
    (rounded as u32, inexact)
}

fn rounded_shift_wide(value: u64, shift: u32) -> (u64, bool) {
    let retained = value >> shift;
    let discarded = value & ((1_u64 << shift) - 1);
    let halfway = 1_u64 << (shift - 1);
    (
        retained + u64::from(discarded > halfway || (discarded == halfway && retained & 1 != 0)),
        discarded != 0,
    )
}

/// Pack binary32 to binary16 using source storage round-to-nearest/ties-to-even.
/// NaN payloads retain their signaling bit; their operation owns invalid status.
/// Finite inexact tiny casts and overflow return source-compatible status bits.
pub fn pack(bits: u32) -> (u16, ErrorFlags) {
    let sign = ((bits >> 16) & 0x8000) as u16;
    let absolute = bits & 0x7fffffff;
    let fraction = bits & 0x7fffff;
    let exponent = ((bits >> 23) & 255) as i32;
    if exponent == 255 {
        let payload = if fraction == 0 {
            0
        } else {
            ((fraction >> 13) as u16).max(1)
        };
        return (sign | 0x7c00 | payload, ErrorFlags::NONE);
    }
    if absolute == 0 {
        return (sign, ErrorFlags::NONE);
    }
    let half_exponent = exponent - 112;
    let (magnitude, inexact) = if half_exponent >= 31 {
        (0x7c00, true)
    } else if half_exponent > 0 {
        let (rounded, inexact) = rounded_shift(fraction, 13);
        (((half_exponent as u32) << 10) + rounded, inexact)
    } else if half_exponent >= -10 {
        rounded_shift(fraction | 0x800000, (14 - half_exponent) as u32)
    } else {
        (0, true)
    };
    let status = if magnitude == 0x7c00 {
        ErrorFlags::OVERFLOW
    } else if absolute < 0x38800000 && inexact {
        ErrorFlags::UNDERFLOW
    } else {
        ErrorFlags::NONE
    };
    (sign | magnitude as u16, status)
}

/// Direct binary64 storage conversion; no intermediate binary32 rounding.
pub fn pack_double(bits: u64) -> (u16, ErrorFlags) {
    let sign = ((bits >> 48) & 0x8000) as u16;
    let absolute = bits & 0x7fffffffffffffff;
    let fraction = bits & 0xfffffffffffff;
    let exponent = ((bits >> 52) & 2047) as i32;
    if exponent == 2047 {
        let payload = if fraction == 0 {
            0
        } else {
            ((fraction >> 42) as u16).max(1)
        };
        return (sign | 0x7c00 | payload, ErrorFlags::NONE);
    }
    if absolute == 0 {
        return (sign, ErrorFlags::NONE);
    }
    let half_exponent = exponent - 1008;
    let (magnitude, inexact) = if half_exponent >= 31 {
        (0x7c00, true)
    } else if half_exponent > 0 {
        let (rounded, inexact) = rounded_shift_wide(fraction, 42);
        (((half_exponent as u64) << 10) + rounded, inexact)
    } else if half_exponent >= -10 {
        rounded_shift_wide(fraction | 0x10000000000000, (43 - half_exponent) as u32)
    } else {
        (0, true)
    };
    let status = if magnitude == 0x7c00 {
        ErrorFlags::OVERFLOW
    } else if absolute < 0x3f10000000000000 && inexact {
        ErrorFlags::UNDERFLOW
    } else {
        ErrorFlags::NONE
    };
    (sign | magnitude as u16, status)
}
