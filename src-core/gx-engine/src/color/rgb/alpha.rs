//! Raw scalar versus ndarray alpha conversion semantics for byte RGB inputs.
use crate::color::{
    array,
    typed::{Buffer, Scalar, Storage, TypedError},
};
use crate::numeric::diagnostics::{self, BinaryOperation, ErrorFlags, OperationEvent};

/// Constructor conversions differ between Python values and NumPy numeric operands.
#[derive(Clone, Debug, PartialEq)]
pub enum AlphaError {
    /// Shared array conversion error.
    Typed(TypedError),
    /// A Python floating NaN cannot be converted to an integer.
    NaN,
    /// A Python floating infinity cannot be converted to an integer.
    Infinite,
    /// Python integer conversion requires a representable uint8 value.
    OutOfBounds(i128),
    /// Python's integer conversion exceeds the platform C long intermediate.
    CLongOverflow,
}
impl From<TypedError> for AlphaError {
    fn from(value: TypedError) -> Self {
        Self::Typed(value)
    }
}

/// Python scalar multiplication has no NumPy floating-error policy.
pub fn multiply_python(values: &mut Buffer) -> Result<(), AlphaError> {
    for value in &mut values.values {
        *value = match *value {
            Scalar::Float(v) => Scalar::Float(
                diagnostics::binary(
                    BinaryOperation::Multiply,
                    crate::numeric::Precision::F64,
                    v,
                    255.,
                )
                .value,
            ),
            Scalar::Integer(v) => {
                Scalar::Integer(v.checked_mul(255).ok_or(AlphaError::CLongOverflow)?)
            }
        };
    }
    Ok(())
}
/// NumPy scalar integer overflow is visible; ndarray integer wrapping is silent.
pub fn multiply_numpy(values: &mut Buffer, scalar: bool) -> Result<OperationEvent, TypedError> {
    let integer_overflow = scalar
        && matches!(values.storage, Storage::Signed(_) | Storage::Unsigned(_))
        && values.values.iter().any(|v| {
            let product = v.integer().wrapping_mul(255);
            values.storage.cast(Scalar::Integer(product)).integer() != product
        });
    let mut event = array::multiply_bytes(values)?;
    if scalar {
        event.operation = "scalar multiply";
    }
    if integer_overflow {
        event.flags = event.flags.union(ErrorFlags::OVERFLOW);
    }
    Ok(event)
}
/// Strict Python/sequence uint8 constructor conversion, without NumPy array wrapping.
pub fn cast_python(values: &mut Buffer) -> Result<(), AlphaError> {
    for value in &mut values.values {
        let integer = match *value {
            Scalar::Integer(v) => v,
            Scalar::Float(v) => {
                if v.is_nan() {
                    return Err(AlphaError::NaN);
                }
                if v.is_infinite() {
                    return Err(AlphaError::Infinite);
                }
                v.trunc() as i128
            }
        };
        if integer < std::ffi::c_long::MIN as i128 || integer > std::ffi::c_long::MAX as i128 {
            return Err(AlphaError::CLongOverflow);
        }
        if !(0..=255).contains(&integer) {
            return Err(AlphaError::OutOfBounds(integer));
        }
        *value = Scalar::Integer(integer);
    }
    values.storage = Storage::Unsigned(8);
    Ok(())
}

/// NumPy.ma multiplies in its strong scalar promotion domain before reading live masks.
pub fn multiply_masked(values: &mut Buffer) -> Result<OperationEvent, TypedError> {
    let promoted = values.storage.promoted(Storage::Signed(64));
    let mut flags = ErrorFlags::NONE;
    for value in &mut values.values {
        let result = promoted.inplace_outcome(
            *value,
            Scalar::Integer(255),
            Storage::Signed(64),
            crate::color::typed::Operation::Multiply,
        )?;
        *value = result.value;
        flags = flags.union(result.flags);
    }
    values.storage = promoted;
    Ok(OperationEvent {
        operation: "multiply",
        flags,
        ignored_flags: ErrorFlags::DIVIDE.union(ErrorFlags::INVALID),
    })
}
/// Restore masked data only after multiplication callbacks have completed.
pub fn restore_masked(
    values: &mut Buffer,
    current: &Buffer,
    mask: &[bool],
) -> Result<(), TypedError> {
    if values.shape != current.shape || mask.len() != values.values.len() {
        return Err(TypedError::Shape);
    }
    if values.shape.is_empty() && mask.first() == Some(&true) {
        values.storage = Storage::Float(crate::numeric::Precision::F64);
        values.values[0] = Scalar::Float(0.);
        return Ok(());
    }
    for ((value, current), masked) in values.values.iter_mut().zip(&current.values).zip(mask) {
        if *masked {
            *value = values.storage.cast(*current);
        }
    }
    Ok(())
}
