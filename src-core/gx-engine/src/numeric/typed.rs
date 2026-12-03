//! Real ndarray storage and arithmetic semantics independent of consuming domains.
use super::Precision;
use crate::numeric::diagnostics::{self, BinaryOperation, ErrorFlags, IntegerCast};

/// Scalar operation semantics, distinct from ndarray loops and in-place casting.
pub mod scalar;

/// Lossless scalar storage for every supported real NumPy dtype.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Scalar {
    /// IEEE binary16/32/64 values, promoted losslessly for transport.
    Float(f64),
    /// Signed and unsigned integer values, including uint64.
    Integer(i128),
}
impl Scalar {
    /// Convert using the requested floating arithmetic stage.
    pub fn float(self) -> f64 {
        match self {
            Self::Float(v) => v,
            Self::Integer(v) => v as f64,
        }
    }
    /// Borrow exact integer storage; float conversion is reserved for assignment.
    pub fn integer(self) -> i128 {
        match self {
            Self::Integer(v) => v,
            Self::Float(v) => v as i128,
        }
    }
}

/// One typed arithmetic result and its native IEEE statuses.
#[derive(Clone, Copy, Debug)]
pub struct Outcome {
    /// Rounded result in the output storage.
    pub value: Scalar,
    /// Full operation status before host-local suppression.
    pub flags: ErrorFlags,
}

/// Numeric dtype independent of array shape and channel interpretation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Storage {
    /// Boolean storage.
    Bool,
    /// Signed integer bit width (8, 16, 32, or 64).
    Signed(u8),
    /// Unsigned integer bit width (8, 16, 32, or 64).
    Unsigned(u8),
    /// Floating storage precision.
    Float(Precision),
}

/// Arithmetic requested by the original in-place ndarray operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    /// Channel addition.
    Add,
    /// Subtractive color combination.
    Subtract,
    /// Alpha multiplication.
    Multiply,
}

/// Typed color-operation error, retaining operand metadata for Python exceptions.
#[derive(Clone, Debug, PartialEq)]
pub enum TypedError {
    /// The promoted arithmetic result cannot use NumPy same-kind assignment.
    Casting {
        /// Arithmetic ufunc that requested assignment.
        operation: Operation,
        /// Promoted arithmetic result dtype.
        result: Storage,
        /// Existing output ndarray dtype.
        target: Storage,
    },
    /// A weak Python integer cannot be represented by the input ndarray dtype.
    Overflow,
    /// Array shape or color channel count is invalid.
    Shape,
    /// Byte output requires clipped multivariate colors.
    ClipBytes,
    /// Allocation failed before output publication.
    Capacity,
}

/// Pinned NumPy float-to-uint8 conversion uses an int32 intermediate.
/// Values outside that conversion domain (including NaN/Inf) produce zero.
pub fn byte_cast(value: f64) -> u8 {
    integer_float_cast(value, false, 8) as u8
}

fn signed_wrap(value: i128, bits: u8) -> i128 {
    let modulus = 1_i128 << bits;
    let value = value.rem_euclid(modulus);
    if value >= modulus / 2 {
        value - modulus
    } else {
        value
    }
}
fn integer_float_cast(value: f64, signed: bool, bits: u8) -> i128 {
    if !signed && bits == 64 {
        if value.is_finite() && (0. ..18446744073709551616.).contains(&value) {
            return value.trunc() as u64 as i128;
        }
        if value.is_finite() && (-9223372036854775808. ..0.).contains(&value) {
            return value.trunc() as i64 as u64 as i128;
        }
        return 1_i128 << 63;
    }
    let conversion_bits = if bits < 32 || (signed && bits == 32) {
        32
    } else {
        64
    };
    let limit = 2_f64.powi(conversion_bits - 1);
    let integer = if value.is_finite() && value >= -limit && value < limit {
        value.trunc() as i128
    } else {
        -(1_i128 << (conversion_bits - 1))
    };
    if signed {
        signed_wrap(integer, bits)
    } else {
        integer.rem_euclid(1_i128 << bits)
    }
}

impl Storage {
    /// Stable NumPy dtype spelling used at query and exception boundaries.
    pub fn name(self) -> &'static str {
        match self {
            Self::Bool => "bool",
            Self::Signed(8) => "int8",
            Self::Signed(16) => "int16",
            Self::Signed(32) => "int32",
            Self::Signed(_) => "int64",
            Self::Unsigned(8) => "uint8",
            Self::Unsigned(16) => "uint16",
            Self::Unsigned(32) => "uint32",
            Self::Unsigned(_) => "uint64",
            Self::Float(Precision::F16) => "float16",
            Self::Float(Precision::F32) => "float32",
            Self::Float(Precision::F64) => "float64",
        }
    }
    /// NumPy assignment conversion, separate from in-place arithmetic casting rules.
    pub fn cast(self, value: Scalar) -> Scalar {
        match self {
            Self::Float(p) => Scalar::Float(p.round(value.float())),
            Self::Bool => Scalar::Integer(i128::from(value.float() != 0.)),
            Self::Signed(bits) => Scalar::Integer(match value {
                Scalar::Integer(v) => signed_wrap(v, bits),
                Scalar::Float(v) => integer_float_cast(v, true, bits),
            }),
            Self::Unsigned(bits) => Scalar::Integer(match value {
                Scalar::Integer(v) => v.rem_euclid(1_i128 << bits),
                Scalar::Float(v) => integer_float_cast(v, false, bits),
            }),
        }
    }
    /// IEEE status for a real storage conversion, separate from integer wrapping.
    pub fn cast_flags(self, value: Scalar) -> ErrorFlags {
        if let Self::Float(p) = self {
            return diagnostics::cast_float(value.float(), p).flags;
        }
        let Scalar::Float(value) = value else {
            return ErrorFlags::NONE;
        };
        match self {
            Self::Float(_) => unreachable!("floating conversion handled above"),
            Self::Bool => ErrorFlags::NONE,
            Self::Unsigned(64) => diagnostics::cast_integer(value, IntegerCast::Unsigned64),
            Self::Signed(64) | Self::Unsigned(32) => {
                diagnostics::cast_integer(value, IntegerCast::Signed64)
            }
            _ => diagnostics::cast_integer(value, IntegerCast::Signed32),
        }
    }
    /// Clamp a typed channel without changing storage precision.
    pub fn clip_unit(self, value: Scalar) -> Scalar {
        if value.float() < 0. {
            self.cast(Scalar::Integer(0))
        } else if value.float() > 1. {
            self.cast(Scalar::Integer(1))
        } else {
            value
        }
    }
    fn kind(self) -> u8 {
        match self {
            Self::Bool => 0,
            Self::Unsigned(_) => 1,
            Self::Signed(_) => 2,
            Self::Float(_) => 3,
        }
    }
    fn float_precision(self) -> Precision {
        match self {
            Self::Float(p) => p,
            Self::Bool | Self::Signed(8) | Self::Unsigned(8) => Precision::F16,
            Self::Signed(16) | Self::Unsigned(16) => Precision::F32,
            _ => Precision::F64,
        }
    }
    /// Binary dtype promotion for two real ndarray operands.
    pub fn promoted(self, other: Self) -> Self {
        if matches!(self, Self::Float(_)) || matches!(other, Self::Float(_)) {
            let a = self.float_precision();
            let b = other.float_precision();
            return Self::Float(if a == Precision::F64 || b == Precision::F64 {
                Precision::F64
            } else if a == Precision::F32 || b == Precision::F32 {
                Precision::F32
            } else {
                Precision::F16
            });
        }
        match (self, other) {
            (Self::Bool, value) | (value, Self::Bool) => value,
            (Self::Signed(a), Self::Signed(b)) => Self::Signed(a.max(b)),
            (Self::Unsigned(a), Self::Unsigned(b)) => Self::Unsigned(a.max(b)),
            (Self::Signed(a), Self::Unsigned(b)) | (Self::Unsigned(b), Self::Signed(a)) => {
                if a > b {
                    Self::Signed(a)
                } else if b == 64 {
                    Self::Float(Precision::F64)
                } else {
                    Self::Signed(b * 2)
                }
            }
            _ => unreachable!("floating operands were handled above"),
        }
    }
    /// Apply an in-place operation using promoted arithmetic before destination rounding.
    pub fn inplace(
        self,
        left: Scalar,
        right: Scalar,
        right_storage: Self,
        operation: Operation,
    ) -> Result<Scalar, TypedError> {
        self.inplace_outcome(left, right, right_storage, operation)
            .map(|result| result.value)
    }
    /// Apply the same arithmetic while retaining per-operation floating status.
    pub fn inplace_outcome(
        self,
        left: Scalar,
        right: Scalar,
        right_storage: Self,
        operation: Operation,
    ) -> Result<Outcome, TypedError> {
        let result = self.promoted(right_storage);
        if result.kind() > self.kind() || (result == Self::Bool && operation == Operation::Subtract)
        {
            return Err(TypedError::Casting {
                operation,
                result,
                target: self,
            });
        }
        let mut flags = result.cast_flags(left).union(result.cast_flags(right));
        let left = result.cast(left);
        let right = result.cast(right);
        let value = match result {
            Self::Float(p) => {
                let operation = match operation {
                    Operation::Add => BinaryOperation::Add,
                    Operation::Subtract => BinaryOperation::Subtract,
                    Operation::Multiply => BinaryOperation::Multiply,
                };
                let outcome = diagnostics::binary(operation, p, left.float(), right.float());
                flags = flags.union(outcome.flags);
                Scalar::Float(outcome.value)
            }
            Self::Bool => Scalar::Integer(i128::from(match operation {
                Operation::Add => left.integer() != 0 || right.integer() != 0,
                Operation::Multiply => left.integer() != 0 && right.integer() != 0,
                Operation::Subtract => false,
            })),
            _ => result.cast(Scalar::Integer(match operation {
                Operation::Add => left.integer().wrapping_add(right.integer()),
                Operation::Subtract => left.integer().wrapping_sub(right.integer()),
                Operation::Multiply => left.integer().wrapping_mul(right.integer()),
            })),
        };
        flags = flags.union(self.cast_flags(value));
        Ok(Outcome {
            value: self.cast(value),
            flags,
        })
    }
    /// Python integer operands are weak scalars and must fit the destination integer dtype.
    pub fn weak_integer(
        self,
        value: Scalar,
        number: i128,
        operation: Operation,
    ) -> Result<Scalar, TypedError> {
        if self == Self::Bool {
            return Err(TypedError::Casting {
                operation,
                result: Self::Signed(64),
                target: self,
            });
        }
        if matches!(self, Self::Signed(_) | Self::Unsigned(_))
            && self.cast(Scalar::Integer(number)).integer() != number
        {
            return Err(TypedError::Overflow);
        }
        self.inplace(value, self.cast(Scalar::Integer(number)), self, operation)
    }
    /// Multiplication by 255 followed by NumPy uint8 casting, with original dtype retained.
    pub fn byte(self, value: Scalar) -> Result<u8, TypedError> {
        if self == Self::Signed(8) {
            return Err(TypedError::Overflow);
        }
        if self == Self::Bool {
            return Ok(if value.integer() == 0 { 0 } else { 255 });
        }
        let value = self.weak_integer(value, 255, Operation::Multiply)?;
        Ok(match value {
            Scalar::Float(v) => byte_cast(v),
            Scalar::Integer(v) => v.rem_euclid(256) as u8,
        })
    }
}

/// Flat real ndarray declaration used by composition and bivariate LUT operations.
#[derive(Clone, Debug)]
pub struct Buffer {
    /// Exact storage dtype.
    pub storage: Storage,
    /// Flat values in logical C order.
    pub values: Vec<Scalar>,
    /// Public ndarray shape.
    pub shape: Vec<usize>,
}
