//! Scalar arithmetic after operand promotion, without host callbacks or casts.
use super::{Operation, Outcome, Scalar, Storage};
use crate::numeric::{
    Precision, complex, diagnostics::ErrorFlags, float_storage, half_storage, runtime_status,
};
use matplotlib_gx_numeric_runtime::{self as runtime, RuntimeError};

/// Declared source compiler's signed-64 multiplication diagnostic protocol.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum IntegerMultiplyMode {
    /// Compiler overflow intrinsic, including the signed minimum boundary.
    Checked,
    /// NumPy's absolute-value guard when the compiler intrinsic is unavailable.
    AbsoluteGuard,
}

fn opcode(operation: Operation) -> runtime::Operation {
    match operation {
        Operation::Add => runtime::Operation::Add,
        Operation::Subtract => runtime::Operation::Subtract,
        Operation::Multiply => runtime::Operation::Multiply,
    }
}

/// Execute one scalar floating instruction at its declared precision.
pub fn floating(
    precision: Precision,
    operation: Operation,
    left: f64,
    right: f64,
) -> Result<crate::numeric::diagnostics::Outcome, RuntimeError> {
    let (value, flags) = if precision == Precision::F64 {
        let mut output = [0.];
        let status =
            runtime::evaluate_f64(opcode(operation), &[left], Some(&[right]), &mut output)?;
        (output[0], runtime_status::flags(status))
    } else {
        let mut output = [0_f32];
        let status = runtime::evaluate_f32(
            opcode(operation),
            &[float_storage::narrow_single_storage(left)],
            Some(&[float_storage::narrow_single_storage(right)]),
            &mut output,
        )?;
        let flags = runtime_status::flags(status);
        if precision == Precision::F16 {
            // NumPy scalar half arithmetic executes a binary32 instruction and
            // then uses its storage codec, independent of the FENV rounding mode.
            let (bits, cast) = half_storage::pack(output[0].to_bits());
            (
                f64::from_bits(float_storage::widen_half(bits)),
                flags.union(cast),
            )
        } else {
            (
                f64::from_bits(float_storage::widen_single(output[0].to_bits())),
                flags,
            )
        }
    };
    // The pinned scalar loop retains the left NaN for real instructions.
    // This is a storage selection after the one arithmetic/status evaluation.
    let value = float_storage::propagate_nan(value, &[left, right]);
    Ok(crate::numeric::diagnostics::Outcome { value, flags })
}

/// Real scalar arithmetic; integer overflow is observable even when it wraps.
/// Both inputs must already belong to `storage`; promotion is a separate stage.
pub fn real(
    storage: Storage,
    operation: Operation,
    left: Scalar,
    right: Scalar,
    integer_mode: IntegerMultiplyMode,
) -> Result<Outcome, RuntimeError> {
    if let Storage::Float(precision) = storage {
        let result = floating(precision, operation, left.float(), right.float())?;
        return Ok(Outcome {
            value: Scalar::Float(result.value),
            flags: result.flags,
        });
    }
    if storage == Storage::Bool {
        let (a, b) = (left.integer() != 0, right.integer() != 0);
        return Ok(Outcome {
            value: Scalar::Integer(i128::from(match operation {
                Operation::Add => a || b,
                Operation::Multiply => a && b,
                Operation::Subtract => return Err(RuntimeError::Declaration),
            })),
            flags: ErrorFlags::NONE,
        });
    }
    if !matches!(
        storage,
        Storage::Signed(8 | 16 | 32 | 64) | Storage::Unsigned(8 | 16 | 32 | 64)
    ) {
        return Err(RuntimeError::Declaration);
    }
    let (a, b) = (left.integer(), right.integer());
    let (wrapped, wide_overflow) = match operation {
        Operation::Add => a.overflowing_add(b),
        Operation::Subtract => a.overflowing_sub(b),
        Operation::Multiply => a.overflowing_mul(b),
    };
    let value = storage.cast(Scalar::Integer(wrapped));
    let overflow = if storage == Storage::Signed(64)
        && operation == Operation::Multiply
        && integer_mode == IntegerMultiplyMode::AbsoluteGuard
    {
        // The source fallback uses signed llabs and a positive maximum. Retain
        // its asymmetric minimum-value warning behavior without signed C UB.
        let (a, b) = (a as i64, b as i64);
        ((a | b) >= (1_i64 << 31) || (a | b) < 0)
            && a != 0
            && b.wrapping_abs() > (i64::MAX / a).wrapping_abs()
    } else {
        wide_overflow || value.integer() != wrapped
    };
    Ok(Outcome {
        value,
        flags: if overflow {
            ErrorFlags::OVERFLOW
        } else {
            ErrorFlags::NONE
        },
    })
}

/// Complex scalar arithmetic uses four independently rounded products.
/// Array SIMD/overlap FMA modes are deliberately separate from this protocol.
pub fn complex(
    precision: Precision,
    operation: Operation,
    left: complex::Value,
    right: complex::Value,
) -> Result<complex::Outcome, RuntimeError> {
    if precision == Precision::F16 {
        return Err(RuntimeError::Declaration);
    }
    let mut flags = ErrorFlags::NONE;
    let mut step = |operation, a, b| -> Result<f64, RuntimeError> {
        let result = floating(precision, operation, a, b)?;
        flags = flags.union(result.flags);
        // Binary32 complex commutative instructions retain the right register;
        // binary64 scalar expressions and subtraction retain the left one.
        Ok(
            if precision == Precision::F32 && operation != Operation::Subtract {
                float_storage::propagate_nan(result.value, &[b, a])
            } else {
                result.value
            },
        )
    };
    let value = complex_steps(operation, left, right, &mut step)?;
    Ok(complex::Outcome { value, flags })
}

fn complex_steps(
    operation: Operation,
    left: complex::Value,
    right: complex::Value,
    step: &mut impl FnMut(Operation, f64, f64) -> Result<f64, RuntimeError>,
) -> Result<complex::Value, RuntimeError> {
    Ok(if operation == Operation::Multiply {
        let rr = step(Operation::Multiply, left.real, right.real)?;
        let ii = step(Operation::Multiply, left.imaginary, right.imaginary)?;
        let real = step(Operation::Subtract, rr, ii)?;
        let ri = step(Operation::Multiply, left.real, right.imaginary)?;
        let ir = step(Operation::Multiply, left.imaginary, right.real)?;
        complex::Value {
            real,
            imaginary: step(Operation::Add, ri, ir)?,
        }
    } else {
        complex::Value {
            real: step(operation, left.real, right.real)?,
            imaginary: step(operation, left.imaginary, right.imaginary)?,
        }
    })
}

/// Python complex operators retain the binary64 result without publishing
/// NumPy's scalar diagnostic events.
pub fn python_complex(
    operation: Operation,
    left: complex::Value,
    right: complex::Value,
) -> Result<complex::Value, RuntimeError> {
    complex(Precision::F64, operation, left, right).map(|outcome| outcome.value)
}

/// Uncontracted multiplication with the declared source register priorities.
/// Extended loops retain right commutative operands; baseline binary64 retains
/// right multiplication operands and left addition operands.
fn complex_unfused_ufunc(
    precision: Precision,
    left: complex::Value,
    right: complex::Value,
    extended: bool,
) -> Result<complex::Outcome, RuntimeError> {
    let mut flags = ErrorFlags::NONE;
    let value = complex_steps(Operation::Multiply, left, right, &mut |operation, a, b| {
        let result = floating(precision, operation, a, b)?;
        flags = flags.union(result.flags);
        let right_nan =
            extended || (precision == Precision::F64 && operation == Operation::Multiply);
        Ok(if operation == Operation::Subtract || !right_nan {
            result.value
        } else {
            float_storage::propagate_nan(result.value, &[b, a])
        })
    })?;
    Ok(complex::Outcome { value, flags })
}

/// Zero-dimensional complex ufunc dispatch, with the declared extended-storage
/// loop kept distinct even on Windows where it shares binary64 component size.
pub fn complex_ufunc(
    precision: Precision,
    operation: Operation,
    left: complex::Value,
    right: complex::Value,
    extended: bool,
    fused: bool,
) -> Result<complex::Outcome, RuntimeError> {
    if operation == Operation::Multiply {
        return if extended {
            complex_unfused_ufunc(precision, left, right, true)
        } else if !fused {
            complex_unfused_ufunc(precision, left, right, false)
        } else {
            complex::binary(
                crate::numeric::diagnostics::BinaryOperation::Multiply,
                precision,
                left,
                right,
                complex::MultiplyMode::Vector,
            )
        };
    }
    let mut result = complex(precision, operation, left, right)?;
    if operation == Operation::Add {
        let (first, second) = if extended {
            (right, left)
        } else {
            (left, right)
        };
        result.value.real =
            float_storage::propagate_nan(result.value.real, &[first.real, second.real]);
        result.value.imaginary = float_storage::propagate_nan(
            result.value.imaginary,
            &[first.imaginary, second.imaginary],
        );
    }
    Ok(result)
}
