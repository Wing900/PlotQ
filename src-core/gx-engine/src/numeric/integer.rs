//! Exact arithmetic over signed little-endian integer declarations.

/// Subtract arbitrary signed two's-complement integers without a floating conversion.
/// The returned canonical byte sequence retains one sign bit and represents zero as [0].
pub fn subtract_signed(left: &[u8], right: &[u8]) -> Vec<u8> {
    let left_sign = if left.last().is_some_and(|v| v & 128 != 0) {
        255
    } else {
        0
    };
    let right_sign = if right.last().is_some_and(|v| v & 128 != 0) {
        255
    } else {
        0
    };
    let width = left.len().max(right.len()) + 1;
    let mut result = Vec::with_capacity(width);
    let mut borrow = false;
    for index in 0..width {
        let a = left.get(index).copied().unwrap_or(left_sign);
        let b = right.get(index).copied().unwrap_or(right_sign);
        let (value, first) = a.overflowing_sub(b);
        let (value, second) = value.overflowing_sub(u8::from(borrow));
        result.push(value);
        borrow = first || second;
    }
    while result.len() > 1 {
        let last = result[result.len() - 1];
        let previous = result[result.len() - 2];
        if (last == 0 && previous & 128 == 0) || (last == 255 && previous & 128 != 0) {
            result.pop();
        } else {
            break;
        }
    }
    result
}
