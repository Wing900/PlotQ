//! Staged scalar-colormap indices, separating copied values from live declarations.
use super::typed::{Buffer, Scalar, Storage, TypedError};
use crate::numeric::diagnostics::{self, BinaryOperation, ErrorFlags, OperationEvent};

fn event(operation: &'static str, flags: ErrorFlags) -> OperationEvent {
    OperationEvent {
        operation,
        flags,
        ignored_flags: ErrorFlags::NONE,
    }
}

/// Copied coordinate authority across observable source-operation boundaries.
pub struct Coordinates {
    data: Buffer,
    factor: Option<Scalar>,
    replacement: Option<Scalar>,
    selected: Vec<bool>,
    over: Option<Scalar>,
}
/// Completed signed indices and the source-shape bad mask.
pub struct Indices {
    /// Signed take(mode=clip) requests, including explicitly declared sentinel rows.
    pub values: Vec<i128>,
    /// Input array dimensions retained for RGBA publication.
    pub shape: Vec<usize>,
    /// Explicit or inferred invalid-data mask.
    pub bad: Vec<bool>,
}
/// Common signed index selection after scaling and upper-endpoint replacement.
pub fn resolve(
    value: Scalar,
    masked: bool,
    infer_nan: bool,
    over: Scalar,
    sentinels: [i128; 3],
) -> (i128, bool) {
    let invalid = masked || (infer_nan && matches!(value,Scalar::Float(v)if v.is_nan()));
    let under = match value {
        Scalar::Integer(v) => v < 0,
        Scalar::Float(v) => v < 0.,
    };
    let beyond = match (value, over) {
        (Scalar::Integer(v), Scalar::Integer(t)) => v >= t,
        _ => value.float() >= over.float(),
    };
    let index = if invalid {
        sentinels[2]
    } else if beyond {
        sentinels[1]
    } else if under {
        sentinels[0]
    } else {
        Storage::Signed(64).cast(value).integer()
    };
    (index, invalid)
}

impl Coordinates {
    /// Retain an independently copied, lossless real ndarray declaration.
    pub fn new(data: Buffer) -> Self {
        Self {
            data,
            factor: None,
            replacement: None,
            selected: Vec::new(),
            over: None,
        }
    }
    /// Floating storage uses scaling; integer storage uses direct indices.
    pub fn floating(&self) -> bool {
        matches!(self.data.storage, Storage::Float(_))
    }
    /// Borrow input shape for validating a freshly declared live mask.
    pub fn shape(&self) -> &[usize] {
        &self.data.shape
    }
    fn integer_operand(&self, value: i128) -> (Scalar, ErrorFlags) {
        match self.data.storage {
            Storage::Float(p) => {
                let outcome = diagnostics::cast_float(value as f64, p);
                (Scalar::Float(outcome.value), outcome.flags)
            }
            _ => (Scalar::Integer(value), ErrorFlags::NONE),
        }
    }
    /// Convert the already captured multiplication factor before evaluating the ufunc.
    pub fn factor(&mut self, count: i128) -> OperationEvent {
        let (factor, flags) = self.integer_operand(count);
        self.factor = Some(factor);
        event("cast", flags)
    }
    /// In-place array multiplication; explicit input masks do not suppress this step.
    pub fn multiply(&mut self) -> Result<OperationEvent, TypedError> {
        let factor = self.factor.ok_or(TypedError::Shape)?;
        let Storage::Float(p) = self.data.storage else {
            return Ok(event("multiply", ErrorFlags::NONE));
        };
        let mut flags = ErrorFlags::NONE;
        for value in &mut self.data.values {
            let result =
                diagnostics::binary(BinaryOperation::Multiply, p, value.float(), factor.float());
            *value = Scalar::Float(result.value);
            flags = flags.union(result.flags);
        }
        Ok(event("multiply", flags))
    }
    /// Evaluate equality using the current count while retaining the captured assignment RHS.
    pub fn upper_compare(&mut self, count: i128) -> Result<OperationEvent, TypedError> {
        let (threshold, flags) = self.integer_operand(count);
        self.replacement = Some(Scalar::Integer(
            count.checked_sub(1).ok_or(TypedError::Overflow)?,
        ));
        self.selected.clear();
        self.selected
            .try_reserve_exact(self.data.values.len())
            .map_err(|_| TypedError::Capacity)?;
        self.selected.extend(
            self.data
                .values
                .iter()
                .map(|value| value.float() == threshold.float()),
        );
        Ok(event("cast", flags))
    }
    /// Convert and assign the captured RHS even when the boolean selection is empty.
    pub fn upper_assign(&mut self) -> Result<OperationEvent, TypedError> {
        let replacement = self.replacement.ok_or(TypedError::Shape)?.integer();
        let (replacement, flags) = self.integer_operand(replacement);
        for (value, selected) in self.data.values.iter_mut().zip(&self.selected) {
            if *selected {
                *value = replacement;
            }
        }
        Ok(event("cast", flags))
    }
    /// Convert the freshly declared upper bound before the >= comparison.
    pub fn over(&mut self, count: i128) -> OperationEvent {
        let (threshold, flags) = self.integer_operand(count);
        self.over = Some(threshold);
        event("cast", flags)
    }
    /// Complete masks and integer casts after all earlier notifications have returned.
    pub fn finish(&self, mask: &[bool], sentinels: [i128; 3]) -> Result<Indices, TypedError> {
        if mask.len() != self.data.values.len() {
            return Err(TypedError::Shape);
        }
        let over = self.over.ok_or(TypedError::Shape)?;
        let explicit = mask.iter().any(|v| *v);
        let mut values = Vec::new();
        let mut bad = Vec::new();
        values
            .try_reserve_exact(mask.len())
            .map_err(|_| TypedError::Capacity)?;
        bad.try_reserve_exact(mask.len())
            .map_err(|_| TypedError::Capacity)?;
        for (&value, &masked) in self.data.values.iter().zip(mask) {
            let (index, invalid) = resolve(value, masked, !explicit, over, sentinels);
            values.push(index);
            bad.push(invalid);
        }
        Ok(Indices {
            values,
            shape: self.data.shape.clone(),
            bad,
        })
    }
}
