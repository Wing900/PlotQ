//! Correctly rounded reciprocal of a Python-style arbitrary signed integer.
use std::cmp::Ordering;

fn compare(left: &[u64], right: &[u64]) -> Ordering {
    left.iter().rev().cmp(right.iter().rev())
}
fn shift(values: &mut [u64], incoming: u64) {
    let mut carry = incoming;
    for value in values {
        let next = *value >> 63;
        *value = (*value << 1) | carry;
        carry = next;
    }
}
fn subtract(left: &mut [u64], right: &[u64]) {
    let mut borrow = false;
    for (left, right) in left.iter_mut().zip(right) {
        let (value, first) = left.overflowing_sub(*right);
        let (value, second) = value.overflowing_sub(u64::from(borrow));
        *left = value;
        borrow = first || second;
    }
}

/// Divide one by a signed little-endian two's-complement integer declaration.
/// Zero returns None; finite and subnormal results use exact nearest-even rounding.
pub fn integer_reciprocal(bytes: &[u8]) -> Option<f64> {
    let negative = bytes.last().is_some_and(|v| v & 128 != 0);
    let mut magnitude = bytes.to_vec();
    if negative {
        let mut carry = true;
        for value in &mut magnitude {
            let (result, next) = (!*value).overflowing_add(u8::from(carry));
            *value = result;
            carry = next;
        }
    }
    let last = magnitude.iter().rposition(|v| *v != 0)?;
    let bits = last * 8 + (8 - magnitude[last].leading_zeros() as usize);
    let sign = u64::from(negative) << 63;
    if bits > 1075 {
        return Some(f64::from_bits(sign));
    }
    let power_of_two = magnitude.iter().map(|v| v.count_ones()).sum::<u32>() == 1;
    let exponent = -(bits as i32) + i32::from(power_of_two);
    let unit = (exponent - 52).max(-1074);
    let numerator_bit = (-unit) as usize;
    let mut denominator = vec![0u64; bits.div_ceil(64) + 1];
    for (index, value) in magnitude[..=last].iter().enumerate() {
        denominator[index / 8] |= u64::from(*value) << (index % 8 * 8);
    }
    let mut remainder = vec![0u64; denominator.len()];
    let mut quotient = 0u64;
    for bit in (0..=numerator_bit).rev() {
        shift(&mut remainder, u64::from(bit == numerator_bit));
        quotient <<= 1;
        if compare(&remainder, &denominator) != Ordering::Less {
            subtract(&mut remainder, &denominator);
            quotient |= 1;
        }
    }
    shift(&mut remainder, 0);
    match compare(&remainder, &denominator) {
        Ordering::Greater => quotient += 1,
        Ordering::Equal if quotient & 1 != 0 => quotient += 1,
        _ => {}
    }
    if quotient == 0 {
        return Some(f64::from_bits(sign));
    }
    let highest = 63 - quotient.leading_zeros() as i32;
    let exponent = highest + unit;
    if exponent < -1022 {
        return Some(f64::from_bits(sign | quotient));
    }
    let significand = if highest > 52 {
        quotient >> (highest - 52)
    } else {
        quotient << (52 - highest)
    };
    Some(f64::from_bits(
        sign | ((exponent + 1023) as u64) << 52 | (significand & ((1 << 52) - 1)),
    ))
}

#[cfg(test)]
mod tests {
    #[test]
    fn independent_python_integer_reciprocals() {
        let cases: &[(&[u8], Option<u64>)] = include!("ratio_reference.rs");
        for &(bytes, expected) in cases {
            assert_eq!(super::integer_reciprocal(bytes).map(f64::to_bits), expected);
        }
    }
}
