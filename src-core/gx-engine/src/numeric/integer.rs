//! Exact arithmetic over signed little-endian integer declarations.

/// Negate a signed two's-complement declaration with one spare sign byte.
pub fn negate_signed(input: &[u8]) -> Vec<u8> {
    subtract_signed(&[0], input)
}

/// Add arbitrary signed declarations without narrowing to a machine integer.
pub fn add_signed(left: &[u8], right: &[u8]) -> Vec<u8> {
    subtract_signed(left, &negate_signed(right))
}

/// Multiply signed declarations through exact base-256 magnitudes.
pub fn multiply_signed(left: &[u8], right: &[u8]) -> Vec<u8> {
    let negative = |v: &[u8]| v.last().is_some_and(|b| b & 128 != 0);
    let a = if negative(left) {
        negate_signed(left)
    } else {
        left.to_vec()
    };
    let b = if negative(right) {
        negate_signed(right)
    } else {
        right.to_vec()
    };
    let mut output = vec![0_u8; a.len() + b.len() + 1];
    for (i, &a) in a.iter().enumerate() {
        let mut carry = 0_u16;
        for (j, &b) in b.iter().enumerate() {
            let value = u16::from(a) * u16::from(b) + u16::from(output[i + j]) + carry;
            output[i + j] = value as u8;
            carry = value >> 8;
        }
        output[i + b.len()] = carry as u8;
    }
    if negative(left) != negative(right) {
        negate_signed(&output)
    } else {
        // Reuse the shared canonical signed declaration codec.
        subtract_signed(&output, &[0])
    }
}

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
