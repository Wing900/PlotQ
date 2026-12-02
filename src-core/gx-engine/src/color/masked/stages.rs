//! Owned masked-array operation results with explicit source restoration boundaries.
use crate::{
    color::{
        power,
        typed::{Buffer, Scalar, Storage, TypedError},
    },
    numeric::{
        Precision,
        diagnostics::{
            self, BinaryOperation, ErrorFlags, OperationEvent,
            unary::{self, UnaryOperation},
        },
    },
};

/// A NumPy scalar and a masked zero-dimensional array select different source operators.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Unmasked NumPy scalar or ndarray returned by a plain operation.
    Plain,
    /// MaskedArray, including a zero-dimensional declaration.
    Masked,
    /// Canonical masked scalar, whose underlying value is zero.
    Constant,
}
/// Data and mask declarations retained independently of a later host callback.
#[derive(Clone, Debug)]
pub struct Value {
    /// Owned real values.
    pub data: Buffer,
    /// Broadcast elementwise mask.
    pub mask: Vec<bool>,
    /// Whether mask storage exists even if every entry is false.
    pub explicit_mask: bool,
    /// Source scalar/array dispatch mode.
    pub kind: Kind,
}
impl Value {
    /// Declare a plain binary64 scalar operand without masked semantics.
    pub fn scalar(value: f64) -> Self {
        Self {
            data: Buffer {
                storage: Storage::Float(Precision::F64),
                shape: vec![],
                values: vec![Scalar::Float(value)],
            },
            mask: vec![false],
            explicit_mask: false,
            kind: Kind::Plain,
        }
    }
    /// Validate mask cardinality before consuming a declaration.
    pub fn validate(&self) -> Result<(), TypedError> {
        let count = self
            .data
            .shape
            .iter()
            .try_fold(1usize, |a, b| a.checked_mul(*b))
            .ok_or(TypedError::Capacity)?;
        if self.mask.len() == self.data.values.len() && count == self.data.values.len() {
            Ok(())
        } else {
            Err(TypedError::Shape)
        }
    }
    fn at(&self, index: usize, output: &[usize]) -> (f64, bool) {
        let index = crate::numeric::broadcast::source_index(&self.data.shape, output, index);
        (self.data.values[index].float(), self.mask[index])
    }
}

/// One numerical operation and its unpublished floating environment status.
pub struct Evaluation {
    /// Owned result; masked postprocessing is intentionally a separate stage.
    pub value: Value,
    /// Source notification, emitted before the later restore/invalid-mask phase.
    pub event: OperationEvent,
}
fn event(operation: &'static str, flags: ErrorFlags, masked: bool) -> OperationEvent {
    OperationEvent {
        operation,
        flags,
        ignored_flags: if masked {
            ErrorFlags::DIVIDE.union(ErrorFlags::INVALID)
        } else {
            ErrorFlags::NONE
        },
    }
}
fn shape(left: &Value, right: &Value) -> Result<Vec<usize>, TypedError> {
    left.validate()?;
    right.validate()?;
    crate::numeric::broadcast::shape(&left.data.shape, &right.data.shape).ok_or(TypedError::Shape)
}
/// Run a binary64 source operation once, before publishing and reading live masks.
pub fn binary(
    left: &Value,
    right: &Value,
    operation: BinaryOperation,
) -> Result<Evaluation, TypedError> {
    let shape = shape(left, right)?;
    let count = shape
        .iter()
        .try_fold(1usize, |a, b| a.checked_mul(*b))
        .ok_or(TypedError::Capacity)?;
    let masked = left.kind != Kind::Plain || right.kind != Kind::Plain;
    let mut flags = ErrorFlags::NONE;
    let mut values = Vec::with_capacity(count);
    for index in 0..count {
        let result = diagnostics::binary(
            operation,
            Precision::F64,
            left.at(index, &shape).0,
            right.at(index, &shape).0,
        );
        values.push(Scalar::Float(result.value));
        flags = flags.union(result.flags);
    }
    let scalar = shape.is_empty() && !masked;
    let name = match (operation, scalar) {
        (BinaryOperation::Add, false) => "add",
        (BinaryOperation::Add, true) => "scalar add",
        (BinaryOperation::Subtract, false) => "subtract",
        (BinaryOperation::Subtract, true) => "scalar subtract",
        (BinaryOperation::Multiply, false) => "multiply",
        (BinaryOperation::Multiply, true) => "scalar multiply",
        (BinaryOperation::Divide, false) => "divide",
        (BinaryOperation::Divide, true) => "scalar divide",
    };
    Ok(Evaluation {
        value: Value {
            data: Buffer {
                storage: Storage::Float(Precision::F64),
                shape,
                values,
            },
            mask: vec![false; count],
            explicit_mask: false,
            kind: if masked { Kind::Masked } else { Kind::Plain },
        },
        event: event(name, flags, masked),
    })
}
/// Restore current left data after a masked binary callback and union current masks.
pub fn restore_binary(result: &mut Value, left: &Value, right: &Value) -> Result<(), TypedError> {
    if shape(left, right)? != result.data.shape {
        return Err(TypedError::Shape);
    }
    result.explicit_mask = left.explicit_mask || right.explicit_mask;
    for (index, value) in result.data.values.iter_mut().enumerate() {
        let (source, a) = left.at(index, &result.data.shape);
        let (_, b) = right.at(index, &result.data.shape);
        result.mask[index] = a || b;
        if a || b {
            *value = Scalar::Float(source);
        }
    }
    scalar_result(result);
    Ok(())
}
fn scalar_result(result: &mut Value) {
    if result.data.shape.is_empty() {
        if result.mask[0] {
            result.kind = Kind::Constant;
            result.data.values[0] = Scalar::Float(0.);
            result.explicit_mask = true;
        } else {
            result.kind = Kind::Plain;
        }
    }
}
/// Evaluate the source square operator, retaining scalar versus masked ndarray mode.
pub fn square(source: &Value) -> Result<Evaluation, TypedError> {
    source.validate()?;
    let mut output = source.clone();
    let mut flags = ErrorFlags::NONE;
    for value in &mut output.data.values {
        let result = power::evaluate_array(
            value.float(),
            2.,
            Precision::F64,
            !(source.kind == Kind::Plain && source.data.shape.is_empty()),
        );
        *value = Scalar::Float(result.value);
        flags = flags.union(result.flags);
    }
    Ok(Evaluation {
        value: output,
        event: event(
            if source.kind == Kind::Plain && source.data.shape.is_empty() {
                "scalar power"
            } else {
                "power"
            },
            flags,
            source.kind != Kind::Plain,
        ),
    })
}
/// Apply masked power's saved input-mask selection and invalid replacement after publication.
pub fn finish_square(result: &mut Value, source: &Value) -> Result<(), TypedError> {
    if result.data.shape != source.data.shape {
        return Err(TypedError::Shape);
    }
    if source.kind == Kind::Plain {
        return Ok(());
    }
    for (index, value) in result.data.values.iter_mut().enumerate() {
        if source.mask[index] {
            *value = source.data.values[index];
        }
        let invalid = !value.float().is_finite();
        result.mask[index] = source.mask[index] || invalid;
        result.explicit_mask |= invalid;
        if invalid {
            *value = Scalar::Float(1e20);
        }
    }
    if result.data.shape.is_empty() && (source.explicit_mask || result.mask[0]) {
        result.mask[0] = true;
        scalar_result(result);
    }
    Ok(())
}
/// Evaluate square-root on the selected masked ndarray domain before postprocessing.
pub fn sqrt(source: &Value) -> Result<Evaluation, TypedError> {
    source.validate()?;
    let mut output = source.clone();
    let mut flags = ErrorFlags::NONE;
    for value in &mut output.data.values {
        let input = value.float();
        let result = input.sqrt();
        flags = flags.union(unary::unary_status(
            UnaryOperation::SquareRoot,
            Precision::F64,
            input,
            result,
        ));
        *value = Scalar::Float(result);
    }
    Ok(Evaluation {
        value: output,
        event: event("sqrt", flags, false),
    })
}
/// Build the domained unary mask, then restore masked source data after its callback.
pub fn finish_sqrt(result: &mut Value, source: &Value) -> Result<(), TypedError> {
    if result.data.shape != source.data.shape {
        return Err(TypedError::Shape);
    }
    if source.kind == Kind::Plain {
        return Ok(());
    }
    result.explicit_mask = true;
    for (index, value) in result.data.values.iter_mut().enumerate() {
        let raw = source.data.values[index].float();
        let masked = source.mask[index] || raw < 0.;
        result.mask[index] = masked;
        if masked {
            *value = Scalar::Float(0.);
        }
    }
    scalar_result(result);
    Ok(())
}
/// Select rows using the underlying comparison values, independent of its masked flags.
pub fn selected(source: &Value, selection: &[bool]) -> Result<Value, TypedError> {
    if !selection.is_empty() && source.data.values.len() != selection.len() {
        return Err(TypedError::Shape);
    }
    let mut output = source.clone();
    output.data.values = source
        .data
        .values
        .iter()
        .zip(selection)
        .filter_map(|(v, take)| take.then_some(*v))
        .collect();
    output.mask = source
        .mask
        .iter()
        .zip(selection)
        .filter_map(|(v, take)| take.then_some(*v))
        .collect();
    output.data.shape = vec![output.data.values.len()];
    output.kind = if source.kind == Kind::Plain {
        Kind::Plain
    } else {
        Kind::Masked
    };
    Ok(output)
}

/// Establish the masked divide result and zero its masked rows before restoration arithmetic.
pub fn divide_domain(result: &mut Value, left: &Value, right: &Value) -> Result<(), TypedError> {
    if shape(left, right)? != result.data.shape {
        return Err(TypedError::Shape);
    }
    result.explicit_mask = true;
    for (index, value) in result.data.values.iter_mut().enumerate() {
        let (a, ma) = left.at(index, &result.data.shape);
        let (b, mb) = right.at(index, &result.data.shape);
        let masked =
            ma || mb || crate::numeric::mask::division_domain(value.float(), a.abs(), b.abs());
        result.mask[index] = masked;
        if masked {
            *value = Scalar::Float(0.);
        }
    }
    scalar_result(result);
    Ok(())
}
/// Multiply the live numerator by its divide mask; this restoration ufunc has global policy.
pub fn divide_restore_product(result: &Value, left: &Value) -> Result<Evaluation, TypedError> {
    if result.data.shape != left.data.shape {
        return Err(TypedError::Shape);
    }
    let mut output = result.clone();
    let mut flags = ErrorFlags::NONE;
    for (index, value) in output.data.values.iter_mut().enumerate() {
        let outcome = diagnostics::binary(
            BinaryOperation::Multiply,
            Precision::F64,
            f64::from(u8::from(result.mask[index])),
            left.data.values[index].float(),
        );
        *value = Scalar::Float(outcome.value);
        flags = flags.union(outcome.flags);
    }
    Ok(Evaluation {
        value: output,
        event: event("multiply", flags, false),
    })
}
/// Add the mask product in place before its global-policy callback, retaining the divide mask.
pub fn divide_restore_add(
    result: &mut Value,
    product: &Value,
) -> Result<OperationEvent, TypedError> {
    if result.data.shape != product.data.shape {
        return Err(TypedError::Shape);
    }
    let mut flags = ErrorFlags::NONE;
    for (value, product) in result.data.values.iter_mut().zip(&product.data.values) {
        let outcome = diagnostics::binary(
            BinaryOperation::Add,
            Precision::F64,
            value.float(),
            product.float(),
        );
        *value = Scalar::Float(outcome.value);
        flags = flags.union(outcome.flags);
    }
    Ok(event("add", flags, false))
}
