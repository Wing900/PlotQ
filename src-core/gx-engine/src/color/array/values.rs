//! Resident real/complex color arrays sharing shape, promotion and numerical kernels.
use super::operations;
use crate::{
    color::typed::{Buffer, Scalar, Storage, TypedError},
    numeric::{
        Precision, broadcast,
        complex::{self, MultiplyMode, Value},
        diagnostics::{BinaryOperation, ErrorFlags, OperationEvent},
        fused::RuntimeError,
    },
};

/// Array-stage validation or a failure of the native floating environment.
#[derive(Debug)]
pub enum Error {
    /// Typed declaration failure.
    Typed(TypedError),
    /// The single-evaluation runtime could not execute safely.
    Runtime(RuntimeError),
}
impl From<TypedError> for Error {
    fn from(value: TypedError) -> Self {
        Self::Typed(value)
    }
}
impl From<RuntimeError> for Error {
    fn from(value: RuntimeError) -> Self {
        Self::Runtime(value)
    }
}

/// Captured components with one authoritative shape and component dtype.
#[derive(Clone)]
pub struct Array {
    real: Buffer,
    imaginary: Option<Vec<f64>>,
}
/// One newly allocated result and its source operation status.
pub struct Evaluated {
    /// Resident components.
    pub values: Array,
    /// Publication boundary.
    pub event: OperationEvent,
}
impl From<Buffer> for Array {
    fn from(real: Buffer) -> Self {
        Self {
            real,
            imaginary: None,
        }
    }
}
impl From<operations::Evaluated> for Evaluated {
    fn from(value: operations::Evaluated) -> Self {
        Self {
            values: value.values.into(),
            event: value.event,
        }
    }
}
impl Array {
    /// Validate paired complex components without converting either component.
    pub fn complex(real: Buffer, imaginary: Vec<f64>) -> Result<Self, TypedError> {
        if imaginary.len() != real.values.len()
            || !matches!(
                real.storage,
                Storage::Float(Precision::F32 | Precision::F64)
            )
        {
            return Err(TypedError::Shape);
        }
        Ok(Self {
            real,
            imaginary: Some(imaginary),
        })
    }
    /// Real component storage and shared shape declaration.
    pub fn real(&self) -> &Buffer {
        &self.real
    }
    /// Optional imaginary component storage.
    pub fn imaginary(&self) -> Option<&[f64]> {
        self.imaginary.as_deref()
    }
    /// Whether the declaration has a complex dtype, including all-zero imaginary data.
    pub fn is_complex(&self) -> bool {
        self.imaginary.is_some()
    }
    /// Read one component pair without a numerical cast.
    pub fn value(&self, index: usize) -> Value {
        Value {
            real: self.real.values[index].float(),
            imaginary: self.imaginary.as_ref().map_or(0., |v| v[index]),
        }
    }
    /// Copy selected elements into a declared output shape.
    pub fn gather(&self, indices: &[usize], shape: Vec<usize>) -> Result<Self, TypedError> {
        if shape.iter().try_fold(1_usize, |a, b| a.checked_mul(*b)) != Some(indices.len())
            || indices.iter().any(|i| *i >= self.real.values.len())
        {
            return Err(TypedError::Shape);
        }
        Ok(Self {
            real: Buffer {
                storage: self.real.storage,
                shape,
                values: indices.iter().map(|i| self.real.values[*i]).collect(),
            },
            imaginary: self
                .imaginary
                .as_ref()
                .map(|v| indices.iter().map(|i| v[*i]).collect()),
        })
    }
    /// Capture a two-dimensional column, preserving its declared dtype.
    pub fn column(&self, index: usize) -> Result<Self, TypedError> {
        if self.real.shape.len() != 2 || index >= self.real.shape[1] {
            return Err(TypedError::Shape);
        }
        let indices = (0..self.real.shape[0])
            .map(|row| row * self.real.shape[1] + index)
            .collect::<Vec<_>>();
        self.gather(&indices, vec![indices.len()])
    }
    /// Capture a source slice along the first axis, retaining all trailing axes.
    pub fn slice(&self, start: usize, end: usize) -> Result<Self, TypedError> {
        let Some(&rows) = self.real.shape.first() else {
            return Err(TypedError::Shape);
        };
        if start > end || end > rows {
            return Err(TypedError::Shape);
        }
        let width = self.real.shape[1..]
            .iter()
            .try_fold(1_usize, |a, b| a.checked_mul(*b))
            .ok_or(TypedError::Capacity)?;
        let mut shape = self.real.shape.clone();
        shape[0] = end - start;
        self.gather(&(start * width..end * width).collect::<Vec<_>>(), shape)
    }
    /// Change only shape metadata after a checked source indexing operation.
    pub fn reshape(&mut self, shape: Vec<usize>) -> Result<(), TypedError> {
        if shape.iter().try_fold(1_usize, |a, b| a.checked_mul(*b)) != Some(self.real.values.len())
        {
            return Err(TypedError::Shape);
        }
        self.real.shape = shape;
        Ok(())
    }
    /// Widen both components at one optional input-cast boundary.
    pub fn promoted(&self, storage: Storage) -> Evaluated {
        let real = operations::promoted_operand(&self.real, storage);
        let mut event = real.event;
        let imaginary = self.imaginary.as_ref().map(|values| {
            let input = Buffer {
                storage: self.real.storage,
                shape: self.real.shape.clone(),
                values: values.iter().map(|v| Scalar::Float(*v)).collect(),
            };
            let result = operations::promoted_operand(&input, storage);
            event.flags = event.flags.union(result.event.flags);
            result.values.values.iter().map(|v| v.float()).collect()
        });
        Evaluated {
            values: Self {
                real: real.values,
                imaginary,
            },
            event,
        }
    }
    /// Explicit real-double conversion after the host publishes any ComplexWarning.
    pub fn cast_double(&mut self) -> OperationEvent {
        self.imaginary = None;
        operations::cast_double(&mut self.real)
    }
    /// Clip to Python floating unit bounds without generating a comparison warning.
    pub fn clip(&mut self) {
        if let Some(imaginary) = &mut self.imaginary {
            for (real, imaginary) in self.real.values.iter_mut().zip(imaginary) {
                let value = complex::clip_unit(Value {
                    real: real.float(),
                    imaginary: *imaginary,
                });
                *real = Scalar::Float(value.real);
                *imaginary = value.imaginary;
            }
        } else {
            operations::clip_float_bounds(&mut self.real);
        }
    }
    /// Ordered comparison used by monotonicity validation.
    pub fn decreasing(&self) -> (bool, OperationEvent) {
        let mut result = false;
        let mut flags = ErrorFlags::NONE;
        for index in 0..self.real.values.len() {
            if self.is_complex() {
                let compared = complex::less(
                    self.value(index),
                    Value {
                        real: 0.,
                        imaginary: 0.,
                    },
                );
                result |= compared.0;
                flags = flags.union(compared.1);
            } else {
                result |= self.real.values[index].float() < 0.;
            }
        }
        (
            result,
            OperationEvent {
                operation: "less",
                flags,
                ignored_flags: ErrorFlags::NONE,
            },
        )
    }
}

/// Evaluate a broadcast source operation; real-only declarations reuse the real kernel.
pub fn binary(left: &Array, right: &Array, operation: BinaryOperation) -> Result<Evaluated, Error> {
    if !left.is_complex() && !right.is_complex() {
        return Ok(operations::binary(&left.real, &right.real, operation)?.into());
    }
    let shape = broadcast::shape(&left.real.shape, &right.real.shape).ok_or(TypedError::Shape)?;
    let count = shape
        .iter()
        .try_fold(1_usize, |a, b| a.checked_mul(*b))
        .ok_or(TypedError::Capacity)?;
    let storage = operations::output_storage(left.real.storage, right.real.storage, operation);
    let Storage::Float(precision) = storage else {
        return Err(TypedError::Shape.into());
    };
    let left = left.promoted(storage);
    let right = right.promoted(storage);
    let mut flags = left.event.flags.union(right.event.flags);
    let mut real = Vec::new();
    let mut imaginary = Vec::new();
    real.try_reserve_exact(count)
        .map_err(|_| TypedError::Capacity)?;
    imaginary
        .try_reserve_exact(count)
        .map_err(|_| TypedError::Capacity)?;
    for index in 0..count {
        let a = left.values.value(broadcast::source_index(
            &left.values.real.shape,
            &shape,
            index,
        ));
        let b = right.values.value(broadcast::source_index(
            &right.values.real.shape,
            &shape,
            index,
        ));
        let output = complex::binary(operation, precision, a, b, MultiplyMode::Vector)?;
        real.push(Scalar::Float(output.value.real));
        imaginary.push(output.value.imaginary);
        flags = flags.union(output.flags);
    }
    let operation = match operation {
        BinaryOperation::Add => "add",
        BinaryOperation::Subtract => "subtract",
        BinaryOperation::Multiply => "multiply",
        BinaryOperation::Divide => "divide",
    };
    Ok(Evaluated {
        values: Array::complex(
            Buffer {
                storage,
                shape,
                values: real,
            },
            imaginary,
        )?,
        event: OperationEvent {
            operation,
            flags,
            ignored_flags: ErrorFlags::NONE,
        },
    })
}

/// Evaluate complex array power in one scoped source loop after broadcast promotion.
pub fn power(left: &Array, right: &Array) -> Result<Evaluated, Error> {
    if !left.is_complex() && !right.is_complex() {
        return Ok(operations::power(&left.real, &right.real)?.into());
    }
    let shape = broadcast::shape(&left.real.shape, &right.real.shape).ok_or(TypedError::Shape)?;
    let count = shape
        .iter()
        .try_fold(1_usize, |a, b| a.checked_mul(*b))
        .ok_or(TypedError::Capacity)?;
    let storage = operations::output_storage(
        left.real.storage,
        right.real.storage,
        BinaryOperation::Multiply,
    );
    let Storage::Float(precision) = storage else {
        return Err(TypedError::Shape.into());
    };
    let left = left.promoted(storage);
    let right = right.promoted(storage);
    let mut bases = Vec::new();
    let mut exponents = Vec::new();
    let mut output = Vec::new();
    for values in [&mut bases, &mut exponents, &mut output] {
        values
            .try_reserve_exact(count)
            .map_err(|_| TypedError::Capacity)?;
    }
    for index in 0..count {
        bases.push(left.values.value(broadcast::source_index(
            &left.values.real.shape,
            &shape,
            index,
        )));
        exponents.push(right.values.value(broadcast::source_index(
            &right.values.real.shape,
            &shape,
            index,
        )));
    }
    output.resize(
        count,
        Value {
            real: 0.,
            imaginary: 0.,
        },
    );
    let flags = crate::numeric::complex_power::power(precision, &bases, &exponents, &mut output)?
        .union(left.event.flags)
        .union(right.event.flags);
    let imaginary = output.iter().map(|v| v.imaginary).collect();
    Ok(Evaluated {
        values: Array::complex(
            Buffer {
                storage,
                shape,
                values: output.into_iter().map(|v| Scalar::Float(v.real)).collect(),
            },
            imaginary,
        )?,
        event: OperationEvent {
            operation: "power",
            flags,
            ignored_flags: ErrorFlags::NONE,
        },
    })
}

#[cfg(all(test, feature = "test-hooks"))]
mod environment_tests {
    use super::*;
    #[test]
    fn lut_stages_restore_whole_environment() {
        for precision in [Precision::F32, Precision::F64] {
            for mode in 0..8 {
                let code = matplotlib_gx_numeric_runtime::verify_environment(mode, || {
                    let snan = if precision == Precision::F32 {
                        f64::from_bits(crate::numeric::float_storage::widen_single(0x7f800123))
                    } else {
                        f64::from_bits(0x7ff0000000000123)
                    };
                    let source = Array::complex(
                        Buffer {
                            storage: Storage::Float(precision),
                            shape: vec![3],
                            values: vec![Scalar::Float(snan), Scalar::Float(0.), Scalar::Float(1.)],
                        },
                        vec![0.; 3],
                    )
                    .unwrap_or_else(|e| panic!("declaration: {e:?}"));
                    let (mut promoted, _) = crate::numeric::scoped_kernel(|| {
                        source.promoted(Storage::Float(Precision::F64))
                    })
                    .unwrap_or_else(|e| panic!("scope: {e}"));
                    let _ = crate::numeric::scoped_kernel(|| {
                        binary(&source, &source, BinaryOperation::Divide)
                    })
                    .unwrap_or_else(|e| panic!("scope: {e}"))
                    .0
                    .unwrap_or_else(|e| panic!("divide: {e:?}"));
                    let _ = crate::numeric::scoped_kernel(|| source.decreasing())
                        .unwrap_or_else(|e| panic!("scope: {e}"));
                    crate::numeric::scoped_kernel(|| promoted.values.clip())
                        .unwrap_or_else(|e| panic!("scope: {e}"));
                    crate::numeric::scoped_kernel(|| promoted.values.cast_double())
                        .unwrap_or_else(|e| panic!("scope: {e}"));
                });
                assert_eq!(code, 0, "{precision:?} mode {mode}");
            }
        }
    }
}
