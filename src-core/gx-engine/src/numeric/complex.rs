//! Complex array-loop arithmetic with explicit component precision and IEEE status.
//!
//! Division follows the ratio-scaled component order in NumPy 2.5.4
//! `numpy/_core/src/umath/loops.c.src`; component operations share the real
//! diagnostics kernel. This module does not perform storage conversion.
use super::fused::{self, RuntimeError};
use super::{
    Precision,
    diagnostics::{self, BinaryOperation, ErrorFlags},
};

/// Source loop's contracted multiplication order on the pinned NumPy runtime.
#[derive(Clone, Copy, Debug)]
pub enum MultiplyMode {
    /// SIMD evaluates imaginary-component products before fused real products.
    Vector,
    /// Overlapping output rounds the real-times-imaginary product before its imaginary sum.
    Overlapping,
}

/// Two components stored losslessly in the transport's widened representation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Value {
    /// Real component.
    pub real: f64,
    /// Imaginary component.
    pub imaginary: f64,
}

/// Rounded complex result and combined component-operation status.
#[derive(Clone, Copy, Debug)]
pub struct Outcome {
    /// Result at the requested component precision.
    pub value: Value,
    /// Full status from every executed component operation.
    pub flags: ErrorFlags,
}

/// Ordered complex comparison and its short-circuit comparison status.
pub fn less(left: Value, right: Value) -> (bool, ErrorFlags) {
    let real_nan = left.real.is_nan() || right.real.is_nan();
    let same_real = left.real == right.real;
    let imaginary_nan = left.imaginary.is_nan() || right.imaginary.is_nan();
    let signaling = |v: f64| v.is_nan() && v.to_bits() & (1_u64 << 51) == 0;
    let nan_guard_invalid = left.real < right.real
        && (signaling(left.imaginary) || (!left.imaginary.is_nan() && signaling(right.imaginary)));
    let invalid = real_nan || (same_real && imaginary_nan) || nan_guard_invalid;
    let result = (left.real < right.real && !imaginary_nan)
        || (same_real && left.imaginary < right.imaginary);
    (
        result,
        if invalid {
            ErrorFlags::INVALID
        } else {
            ErrorFlags::NONE
        },
    )
}

/// NumPy sort/search total ordering, with NaN-bearing components ordered last.
pub fn sort_less(left: Value, right: Value) -> bool {
    fn category(value: Value) -> u8 {
        u8::from(value.real.is_nan()) * 2 + u8::from(value.imaginary.is_nan())
    }
    let left_category = category(left);
    let right_category = category(right);
    if left_category != right_category {
        return left_category < right_category;
    }
    match left_category {
        0 => {
            left.real < right.real || (left.real == right.real && left.imaginary < right.imaginary)
        }
        1 => left.real < right.real,
        2 => left.imaginary < right.imaginary,
        _ => false,
    }
}

/// Clip to real unit bounds, retaining NaN storage unchanged and suppressing status.
pub fn clip_unit(value: Value) -> Value {
    if value.real.is_nan() || value.imaginary.is_nan() {
        return value;
    }
    let zero = Value {
        real: 0.,
        imaginary: 0.,
    };
    let one = Value {
        real: 1.,
        imaginary: 0.,
    };
    if less(value, zero).0 || value == zero {
        zero
    } else if less(one, value).0 || value == one {
        one
    } else {
        value
    }
}

// NaN payload selection is an instruction/storage rule, separate from computing
// the numeric result and IEEE flags. Source loops have distinct operand priority.
fn storage_is_nan(value: f64) -> bool {
    value.to_bits() & 0x7fff_ffff_ffff_ffff > 0x7ff0_0000_0000_0000
}

fn nan_storage(value: f64, operands: &[f64]) -> f64 {
    operands
        .iter()
        .copied()
        .find(|v| storage_is_nan(*v))
        .map_or(value, |v| f64::from_bits(v.to_bits() | (1_u64 << 51)))
}

struct Arithmetic {
    precision: Precision,
    flags: ErrorFlags,
}
impl Arithmetic {
    fn fused(&mut self, a: f64, b: f64, c: f64) -> Result<f64, RuntimeError> {
        let result = match self.precision {
            Precision::F32 => {
                let recover = super::float_storage::narrow_single_storage;
                fused::fma_f32(recover(a), recover(b), recover(c))?
            }
            Precision::F64 => fused::fma_f64(a, b, c)?,
            Precision::F16 => return Err(RuntimeError::Declaration),
        };
        self.flags = self.flags.union(result.flags);
        Ok(result.value)
    }
    fn fused_vector(
        &mut self,
        a: f64,
        b: f64,
        c: f64,
        subtract: bool,
    ) -> Result<f64, RuntimeError> {
        let value = self.fused(a, b, if subtract { -c } else { c })?;
        Ok(nan_storage(value, &[a, b, c]))
    }
    fn fused_subtract(&mut self, a: f64, b: f64, c: f64) -> Result<f64, RuntimeError> {
        let result = self.fused(a, b, -c)?;
        // FMSUB subtraction does not negate a propagated NaN addend's storage sign.
        Ok(if !storage_is_nan(a) && !storage_is_nan(b) {
            nan_storage(result, &[c])
        } else {
            result
        })
    }
    fn multiply(&mut self, a: Value, b: Value, mode: MultiplyMode) -> Result<Value, RuntimeError> {
        let (real, imaginary) = match mode {
            MultiplyMode::Vector => {
                let ii = self.mul(a.imaginary, b.imaginary);
                let ir = self.mul(a.imaginary, b.real);
                (
                    self.fused_vector(a.real, b.real, ii, true)?,
                    self.fused_vector(a.real, b.imaginary, ir, false)?,
                )
            }
            MultiplyMode::Overlapping => {
                let ii = self.mul(a.imaginary, b.imaginary);
                let ri = self.mul(a.real, b.imaginary);
                (
                    self.fused_subtract(a.real, b.real, ii)?,
                    self.fused(a.imaginary, b.real, ri)?,
                )
            }
        };
        Ok(Value { real, imaginary })
    }
    fn run(&mut self, operation: BinaryOperation, left: f64, right: f64) -> f64 {
        let result = diagnostics::binary(operation, self.precision, left, right);
        self.flags = self.flags.union(result.flags);
        // Commutative array instructions and ordered subtract/divide retain
        // different source-register NaN priority on the pinned runtime.
        // This selects storage bits; arithmetic and status are evaluated only once.
        let (first, second) =
            if matches!(operation, BinaryOperation::Add | BinaryOperation::Multiply) {
                (right, left)
            } else {
                (left, right)
            };
        nan_storage(result.value, &[first, second])
    }
    fn add(&mut self, a: f64, b: f64) -> f64 {
        self.run(BinaryOperation::Add, a, b)
    }
    fn sub(&mut self, a: f64, b: f64) -> f64 {
        self.run(BinaryOperation::Subtract, a, b)
    }
    fn mul(&mut self, a: f64, b: f64) -> f64 {
        self.run(BinaryOperation::Multiply, a, b)
    }
    fn div(&mut self, a: f64, b: f64) -> f64 {
        self.run(BinaryOperation::Divide, a, b)
    }
    fn left_product(&mut self, a: f64, b: f64) -> f64 {
        let value = self.mul(a, b);
        nan_storage(value, &[a])
    }
    fn real_numerator(&mut self, operation: BinaryOperation, a: f64, b: f64) -> f64 {
        let value = self.run(operation, a, b);
        // The pinned double-division real expression keeps its left register.
        if self.precision == Precision::F64 {
            nan_storage(value, &[a])
        } else {
            value
        }
    }
    fn divide(&mut self, a: Value, b: Value) -> Value {
        let ar = b.real.abs();
        let ai = b.imaginary.abs();
        // The source ordered comparison raises invalid for either NaN operand.
        if ar.is_nan() || ai.is_nan() {
            self.flags = self.flags.union(ErrorFlags::INVALID);
        }
        if ar >= ai {
            if ar == 0. && ai == 0. {
                return Value {
                    real: self.div(a.real, ar),
                    imaginary: self.div(a.imaginary, ai),
                };
            }
            let ratio = self.div(b.imaginary, b.real);
            let product = self.mul(b.imaginary, ratio);
            let denominator = self.add(b.real, product);
            let scale = self.div(1., denominator);
            let product = self.mul(a.imaginary, ratio);
            let real = self.real_numerator(BinaryOperation::Add, a.real, product);
            let real = self.real_numerator(BinaryOperation::Multiply, real, scale);
            let product = self.mul(a.real, ratio);
            let imaginary = self.sub(a.imaginary, product);
            Value {
                real,
                imaginary: self.left_product(imaginary, scale),
            }
        } else {
            let ratio = self.div(b.real, b.imaginary);
            let product = self.mul(b.real, ratio);
            let denominator = self.add(b.imaginary, product);
            let scale = self.div(1., denominator);
            let product = self.real_numerator(BinaryOperation::Multiply, a.real, ratio);
            let real = self.real_numerator(BinaryOperation::Add, product, a.imaginary);
            let real = self.real_numerator(BinaryOperation::Multiply, real, scale);
            let product = self.mul(a.imaginary, ratio);
            let imaginary = self.sub(product, a.real);
            Value {
                real,
                imaginary: self.left_product(imaginary, scale),
            }
        }
    }
}

/// Evaluate a complex array operation with its declared multiplication loop order.
///
/// Callers declare binary32 or binary64 component precision. Integer/real operand
/// promotion and host scalar dispatch belong to the caller's source declaration.
/// Floating-environment failures propagate without substituting another algorithm.
pub fn binary(
    operation: BinaryOperation,
    precision: Precision,
    a: Value,
    b: Value,
    mode: MultiplyMode,
) -> Result<Outcome, RuntimeError> {
    if precision == Precision::F16 {
        return Err(RuntimeError::Declaration);
    }
    let mut arithmetic = Arithmetic {
        precision,
        flags: ErrorFlags::NONE,
    };
    let value = match operation {
        BinaryOperation::Add | BinaryOperation::Subtract => Value {
            real: arithmetic.run(operation, a.real, b.real),
            imaginary: arithmetic.run(operation, a.imaginary, b.imaginary),
        },
        BinaryOperation::Multiply => arithmetic.multiply(a, b, mode)?,
        BinaryOperation::Divide => arithmetic.divide(a, b),
    };
    Ok(Outcome {
        value,
        flags: arithmetic.flags,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    include!("complex_reference.rs");
    include!("complex_order_reference.rs");

    #[cfg(feature = "test-hooks")]
    #[test]
    fn payload_selection_is_pure_storage() {
        for mode in 0..8 {
            let status = matplotlib_gx_numeric_runtime::verify_environment(mode, || {
                let signaling = f64::from_bits(0xfff0000000000123);
                let quiet = f64::from_bits(0x7ff8000000000456);
                assert_eq!(nan_storage(0., &[signaling, quiet]).to_bits(), 0xfff8000000000123);
                assert_eq!(nan_storage(0., &[quiet, signaling]).to_bits(), quiet.to_bits());
                assert!(storage_is_nan(signaling));
                assert!(!storage_is_nan(f64::INFINITY));
            });
            assert_eq!(status, 0, "mode {mode}");
        }
    }
    mod simd {
        use super::*;
        include!("complex_simd_reference.rs");
        pub(super) fn cases() -> &'static [(Precision, BinaryOperation, [u64; 6], u8)] {
            CASES
        }
    }

    #[test]
    fn numpy_order_and_clip() {
        for (index, &(bits, expected_less, flags, expected_sort)) in ORDER_CASES.iter().enumerate()
        {
            let [ar, ai, br, bi, cr, ci] = bits.map(f64::from_bits);
            let a = Value {
                real: ar,
                imaginary: ai,
            };
            let b = Value {
                real: br,
                imaginary: bi,
            };
            let actual = less(a, b);
            assert_eq!(
                (actual.0, actual.1.bits()),
                (expected_less, flags),
                "comparison {index}"
            );
            assert_eq!(sort_less(a, b), expected_sort, "sort {index}");
            let actual = clip_unit(a);
            assert_eq!(
                (actual.real.to_bits(), actual.imaginary.to_bits()),
                (cr.to_bits(), ci.to_bits()),
                "clip {index}"
            );
        }
    }

    #[test]
    fn numpy_arithmetic() {
        let mut mismatches = Vec::new();
        for (mode, cases) in [
            (MultiplyMode::Overlapping, CASES),
            (MultiplyMode::Vector, simd::cases()),
        ] {
            for (index, &(precision, operation, bits, expected_flags)) in cases.iter().enumerate() {
                let [ar, ai, br, bi, er, ei] = bits.map(f64::from_bits);
                let actual = binary(
                    operation,
                    precision,
                    Value {
                        real: ar,
                        imaginary: ai,
                    },
                    Value {
                        real: br,
                        imaginary: bi,
                    },
                    mode,
                )
                .unwrap();
                for (actual, expected) in [(actual.value.real, er), (actual.value.imaginary, ei)] {
                    if actual.to_bits() != expected.to_bits() {
                        mismatches.push(format!(
                            "case {index} {mode:?} {operation:?} {precision:?}: {:016x} != {:016x}",
                            actual.to_bits(),
                            expected.to_bits()
                        ));
                    }
                }
                assert_eq!(
                    actual.flags.bits(),
                    expected_flags,
                    "case {index}: {operation:?} {precision:?}"
                );
            }
        }
        assert!(
            mismatches.is_empty(),
            "{} mismatches: {:?}",
            mismatches.len(),
            &mismatches[..mismatches.len().min(30)]
        );
    }
}
