//! Pure real-array leaves for explicit extension expression orchestration.
use super::{
    Float16, Precision, broadcast,
    diagnostics::{self, BinaryOperation, ErrorFlags},
    float_storage, half_storage, transcendental,
    typed::{Buffer, Scalar, Storage},
};
use matplotlib_gx_numeric_runtime::{RuntimeError, scoped_kernel};

/// Closed leaf operations; expression and callback order belong to the caller.
#[derive(Clone, Copy)]
pub enum Operation {
    /// Finite predicate.
    Finite,
    /// Absolute value.
    Absolute,
    /// Round to the nearest integral value with ties to even.
    Round,
    /// Natural logarithm.
    Log,
    /// Addition.
    Add,
    /// Subtraction.
    Subtract,
    /// Multiplication.
    Multiply,
    /// True division.
    Divide,
    /// Equality.
    Equal,
    /// Ordered less-than-or-equal comparison.
    LessEqual,
    /// Boolean conjunction.
    And,
    /// Boolean disjunction.
    Or,
}
/// Checked leaf failure without user callbacks or host state mutation.
#[derive(Debug)]
pub enum Error {
    /// Unsupported or inconsistent typed declaration.
    Declaration,
    /// Operand shapes do not broadcast.
    Shape,
    /// Output allocation failed.
    Allocation,
    /// Native environment or transcendental evaluation failed.
    Runtime(RuntimeError),
}
/// Ephemeral result and status for exactly one source array operation.
pub struct Outcome {
    /// Typed native output.
    pub output: Buffer,
    /// Operation status, published outside the pure scope.
    pub flags: ErrorFlags,
}
fn size(shape: &[usize]) -> Result<usize, Error> {
    shape
        .iter()
        .try_fold(1_usize, |n, &v| n.checked_mul(v).ok_or(Error::Declaration))
}
fn valid_storage(storage: Storage) -> bool {
    match storage {
        Storage::Signed(bits) | Storage::Unsigned(bits) => matches!(bits, 8 | 16 | 32 | 64),
        _ => true,
    }
}
fn validate(input: &Buffer) -> Result<(), Error> {
    if !valid_storage(input.storage) || size(&input.shape)? != input.values.len() {
        return Err(Error::Declaration);
    }
    Ok(())
}
fn output(storage: Storage, shape: Vec<usize>) -> Result<Buffer, Error> {
    let mut values = Vec::new();
    values
        .try_reserve_exact(size(&shape)?)
        .map_err(|_| Error::Allocation)?;
    Ok(Buffer {
        storage,
        shape,
        values,
    })
}

/// Floating loop storage selected by the source log/rint input declaration.
pub fn floating_storage(storage: Storage) -> Result<Storage, Error> {
    if !valid_storage(storage) {
        return Err(Error::Declaration);
    }
    Ok(Storage::Float(match storage {
        Storage::Float(p) => p,
        Storage::Bool | Storage::Signed(8) | Storage::Unsigned(8) => Precision::F16,
        Storage::Signed(16) | Storage::Unsigned(16) => Precision::F32,
        _ => Precision::F64,
    }))
}

/// Evaluate one unary leaf while preserving caller FENV and errno.
pub fn unary(operation: Operation, input: &Buffer, ln_fma32: bool) -> Result<Outcome, Error> {
    scoped_kernel::run(|| unary_inner(operation, input, ln_fma32))
        .map_err(Error::Runtime)?
        .0
}
fn unary_inner(operation: Operation, input: &Buffer, ln_fma32: bool) -> Result<Outcome, Error> {
    validate(input)?;
    let Storage::Float(precision) = floating_storage(input.storage)? else {
        return Err(Error::Declaration);
    };
    let storage = match operation {
        Operation::Finite => Storage::Bool,
        Operation::Log | Operation::Round => Storage::Float(precision),
        Operation::Absolute => input.storage,
        _ => return Err(Error::Declaration),
    };
    let mut result = output(storage, input.shape.clone())?;
    let mut flags = ErrorFlags::NONE;
    if matches!(operation, Operation::Log) {
        let logarithm = if precision == Precision::F32 && ln_fma32 {
            transcendental::Operation::LnFma32
        } else {
            transcendental::Operation::Ln
        };
        match precision {
            Precision::F16 => {
                let input: Vec<_> = input
                    .values
                    .iter()
                    .map(|v| Float16::from_bits(half_storage::pack_double(v.float().to_bits()).0))
                    .collect();
                let mut target = vec![Float16::ZERO; input.len()];
                flags = transcendental::evaluate_f16(logarithm, &input, &mut target)
                    .map_err(Error::Runtime)?;
                result.values = target
                    .into_iter()
                    .map(|v| Scalar::Float(f64::from_bits(float_storage::widen_half(v.to_bits()))))
                    .collect();
            }
            Precision::F32 => {
                let input: Vec<_> = input
                    .values
                    .iter()
                    .map(|v| match input.storage {
                        Storage::Float(Precision::F32) => {
                            float_storage::narrow_single_storage(v.float())
                        }
                        _ => v.float() as f32,
                    })
                    .collect();
                let mut target = vec![0_f32; input.len()];
                flags = transcendental::evaluate_f32(logarithm, &input, &mut target)
                    .map_err(Error::Runtime)?;
                result.values = target
                    .into_iter()
                    .map(|v| {
                        Scalar::Float(f64::from_bits(float_storage::widen_single(v.to_bits())))
                    })
                    .collect();
            }
            Precision::F64 => {
                let input: Vec<_> = input.values.iter().map(|v| v.float()).collect();
                let mut target = vec![0_f64; input.len()];
                flags = transcendental::evaluate_f64(logarithm, &input, &mut target)
                    .map_err(Error::Runtime)?;
                result.values = target.into_iter().map(Scalar::Float).collect();
            }
        }
    } else {
        for &value in &input.values {
            result.values.push(match operation {
                Operation::Finite => Scalar::Integer(i128::from(value.float().is_finite())),
                Operation::Absolute => match value {
                    Scalar::Float(value) => {
                        Scalar::Float(f64::from_bits(value.to_bits() & !(1_u64 << 63)))
                    }
                    Scalar::Integer(value) => storage.cast(Scalar::Integer(value.wrapping_abs())),
                },
                Operation::Round => {
                    let value = value.float();
                    if precision == Precision::F16 && float_storage::is_nan_storage(value) {
                        // Source half rint uses its storage branch before any
                        // floating operation, retaining signaling payload bits.
                        Scalar::Float(value)
                    } else {
                        if diagnostics::signaling(value) {
                            flags = flags.union(ErrorFlags::INVALID);
                        }
                        storage.cast(Scalar::Float(float_storage::propagate_nan(
                            value.round_ties_even(),
                            &[value],
                        )))
                    }
                }
                _ => return Err(Error::Declaration),
            });
        }
    }
    Ok(Outcome {
        output: result,
        flags,
    })
}

/// Evaluate one binary leaf using a metadata-resolved common arithmetic dtype.
pub fn binary(
    operation: Operation,
    left: &Buffer,
    right: &Buffer,
    storage: Storage,
) -> Result<Outcome, Error> {
    scoped_kernel::run(|| binary_inner(operation, left, right, storage))
        .map_err(Error::Runtime)?
        .0
}
fn binary_inner(
    operation: Operation,
    left: &Buffer,
    right: &Buffer,
    storage: Storage,
) -> Result<Outcome, Error> {
    validate(left)?;
    validate(right)?;
    if !valid_storage(storage) {
        return Err(Error::Declaration);
    }
    let shape = broadcast::shape(&left.shape, &right.shape).ok_or(Error::Shape)?;
    let boolean = matches!(
        operation,
        Operation::Equal | Operation::LessEqual | Operation::And | Operation::Or
    );
    let mut result = output(if boolean { Storage::Bool } else { storage }, shape)?;
    let mut flags = ErrorFlags::NONE;
    for i in 0..size(&result.shape)? {
        let mut convert = |input: &Buffer| {
            let value = input.values[broadcast::source_index(&input.shape, &result.shape, i)];
            if input.storage == storage {
                value
            } else {
                if !boolean {
                    flags = flags.union(storage.cast_flags(value));
                }
                storage.cast(value)
            }
        };
        let a = convert(left);
        let b = convert(right);
        let value = if boolean {
            let value = match operation {
                Operation::Equal => match (a, b) {
                    (Scalar::Integer(a), Scalar::Integer(b)) => a == b,
                    _ => a.float() == b.float(),
                },
                Operation::LessEqual => match (a, b) {
                    (Scalar::Integer(a), Scalar::Integer(b)) => a <= b,
                    _ => a.float() <= b.float(),
                },
                Operation::And => a.integer() != 0 && b.integer() != 0,
                Operation::Or => a.integer() != 0 || b.integer() != 0,
                _ => return Err(Error::Declaration),
            };
            Scalar::Integer(i128::from(value))
        } else if let Storage::Float(precision) = storage {
            let operation = match operation {
                Operation::Add => BinaryOperation::Add,
                Operation::Subtract => BinaryOperation::Subtract,
                Operation::Multiply => BinaryOperation::Multiply,
                Operation::Divide => BinaryOperation::Divide,
                _ => return Err(Error::Declaration),
            };
            let outcome = diagnostics::binary(operation, precision, a.float(), b.float());
            flags = flags.union(outcome.flags);
            let operands = if matches!(operation, BinaryOperation::Add | BinaryOperation::Multiply)
            {
                [b.float(), a.float()]
            } else {
                [a.float(), b.float()]
            };
            Scalar::Float(float_storage::propagate_nan(outcome.value, &operands))
        } else {
            let (a, b) = (a.integer(), b.integer());
            storage.cast(Scalar::Integer(match operation {
                Operation::Add => a.wrapping_add(b),
                Operation::Subtract => a.wrapping_sub(b),
                Operation::Multiply => a.wrapping_mul(b),
                _ => return Err(Error::Declaration),
            }))
        };
        result.values.push(value);
    }
    Ok(Outcome {
        output: result,
        flags,
    })
}
