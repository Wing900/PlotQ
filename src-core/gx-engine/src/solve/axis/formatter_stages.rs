//! Ephemeral scalar-format stages with explicit diagnostic publication boundaries.
//! Static source activation awaits independent typed state/error acceptance.
use crate::numeric::{
    Precision,
    diagnostics::{BinaryOperation, ErrorFlags, OperationEvent, binary, cast_float},
};

/// A terminal source error, published after preceding operation diagnostics.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StageError {
    /// Python math.log10 domain error.
    MathDomain,
    /// Python integer conversion of NaN.
    NanInteger,
    /// Python integer conversion of infinity.
    InfiniteInteger,
    /// Python floating power overflow.
    PowerOverflow,
    /// NumPy maximum reduction over an empty array.
    EmptyMaximum,
    /// Unsupported integer storage declaration.
    IntegerStorage,
    /// The pure numeric phase could not preserve its caller's floating environment.
    Environment(matplotlib_gx_numeric_runtime::RuntimeError),
}

/// One pure numeric phase. The host publishes diagnostics before the result/error.
#[derive(Clone, Debug)]
pub struct Stage<T> {
    /// Successful phase product or deferred terminal error.
    pub result: Result<T, StageError>,
    /// Ordered operations; policy is owned by the existing host publisher.
    pub diagnostics: Vec<OperationEvent>,
}

/// Temporary difference product, before the owner rereads its exponent.
#[derive(Clone, Debug)]
pub struct Difference {
    /// Private subtraction output.
    pub values: Vec<f64>,
    /// Arithmetic storage for the following division.
    pub precision: Precision,
}

/// Converted scalar, held across diagnostic callbacks before array ingestion.
#[derive(Clone, Copy, Debug)]
pub struct ScalarCast {
    value: f64,
    precision: Precision,
}

/// Convert a scalar before the host publishes cast events and rereads the array.
pub fn cast_offset(offset: f64, precision: Precision) -> Stage<ScalarCast> {
    let mut diagnostics = Vec::new();
    let value = weak_cast(&mut diagnostics, offset, precision);
    Stage {
        result: Ok(ScalarCast { value, precision }),
        diagnostics,
    }
}

/// Subtract an already converted scalar from the post-callback source array.
pub fn subtract_cast(locations: &[f64], scalar: ScalarCast) -> Stage<Difference> {
    let mut diagnostics = Vec::new();
    let mut values = locations.to_vec();
    let flags = array_binary(
        &mut values,
        scalar.value,
        BinaryOperation::Subtract,
        scalar.precision,
    );
    event(&mut diagnostics, "subtract", flags);
    Stage {
        result: Ok(Difference {
            values,
            precision: scalar.precision,
        }),
        diagnostics,
    }
}

/// Whether a weak Python integer fits the selected NumPy integer storage.
pub fn integer_fits(value: i128, bits: u32, signed: bool) -> bool {
    if !matches!(bits, 8 | 16 | 32 | 64) {
        return false;
    }
    if signed {
        let half = 1_i128 << (bits - 1);
        (-half..half).contains(&value)
    } else {
        (0..(1_i128 << bits)).contains(&value)
    }
}

/// Exact modular array subtraction, followed by the source true-divide promotion.
pub fn subtract_integers(
    locations: &[i128],
    offset: i128,
    bits: u32,
    signed: bool,
) -> Stage<Difference> {
    if !matches!(bits, 8 | 16 | 32 | 64) {
        return Stage {
            result: Err(StageError::IntegerStorage),
            diagnostics: Vec::new(),
        };
    }
    let mask = (1_u128 << bits) - 1;
    let sign = 1_u128 << (bits - 1);
    let values = locations
        .iter()
        .map(|&value| {
            let raw = (value as u128).wrapping_sub(offset as u128) & mask;
            let value = if signed && raw & sign != 0 {
                raw as i128 - (1_i128 << bits)
            } else {
                raw as i128
            };
            value as f64
        })
        .collect();
    Stage {
        result: Ok(Difference {
            values,
            precision: Precision::F64,
        }),
        diagnostics: Vec::new(),
    }
}

/// Temporary normalized values retained only across one _set_format invocation.
#[derive(Clone, Debug)]
pub struct Normalized {
    /// Private copy: mutations of the source locations cannot change this stage.
    pub values: Vec<f64>,
    /// Source ptp, with its zero-span fallbacks already applied.
    pub range: f64,
    /// Arithmetic storage of the normalization and subsequent rounding.
    pub precision: Precision,
}

fn event(events: &mut Vec<OperationEvent>, operation: &'static str, flags: ErrorFlags) {
    if flags != ErrorFlags::NONE {
        events.push(OperationEvent {
            operation,
            flags,
            ignored_flags: ErrorFlags::NONE,
        });
    }
}

fn weak_cast(events: &mut Vec<OperationEvent>, value: f64, precision: Precision) -> f64 {
    let converted = cast_float(value, precision);
    if converted.flags != ErrorFlags::NONE {
        events.push(OperationEvent {
            operation: "cast",
            flags: converted.flags,
            // NumPy weak Python scalars suppress storage underflow while
            // still publishing overflow before the array operation.
            ignored_flags: ErrorFlags::UNDERFLOW,
        });
    }
    converted.value
}
fn array_binary(
    values: &mut [f64],
    right: f64,
    op: BinaryOperation,
    precision: Precision,
) -> ErrorFlags {
    let mut flags = ErrorFlags::NONE;
    for value in values {
        let outcome = binary(op, precision, *value, right);
        *value = outcome.value;
        flags = flags.union(outcome.flags);
    }
    flags
}

/// Subtract the published offset before reading the owner's exponent.
pub fn subtract(locations: &[f64], offset: f64, precision: Precision) -> Stage<Difference> {
    let mut diagnostics = Vec::new();
    let mut values = locations.to_vec();
    let converted = weak_cast(&mut diagnostics, offset, precision);
    let flags = array_binary(&mut values, converted, BinaryOperation::Subtract, precision);
    event(&mut diagnostics, "subtract", flags);
    Stage {
        result: Ok(Difference { values, precision }),
        diagnostics,
    }
}

/// Divide and calculate range after the host publishes subtraction events.
pub fn normalize(difference: &Difference, order: i32) -> Stage<Normalized> {
    let mut diagnostics = Vec::new();
    let mut values = difference.values.clone();
    let precision = difference.precision;
    // Python evaluates subtraction before evaluating the floating power.
    let scale = 10_f64.powf(f64::from(order));
    if scale.is_infinite() {
        return Stage {
            result: Err(StageError::PowerOverflow),
            diagnostics,
        };
    }
    let converted = weak_cast(&mut diagnostics, scale, precision);
    let flags = array_binary(&mut values, converted, BinaryOperation::Divide, precision);
    event(&mut diagnostics, "divide", flags);
    let mut low = f64::INFINITY;
    let mut high = f64::NEG_INFINITY;
    for &v in &values {
        if v.is_nan() {
            low = f64::NAN;
            high = f64::NAN;
            break;
        }
        low = low.min(v);
        high = high.max(v);
    }
    if values.is_empty() {
        return Stage {
            result: Err(StageError::EmptyMaximum),
            diagnostics,
        };
    }
    let difference = binary(BinaryOperation::Subtract, precision, high, low);
    event(&mut diagnostics, "subtract", difference.flags);
    let mut range = difference.value;
    if range == 0.0 {
        range = values.iter().fold(0_f64, |m, v| m.max(v.abs()));
    }
    if range == 0.0 {
        range = 1.0;
    }
    Stage {
        result: Ok(Normalized {
            values,
            range,
            precision,
        }),
        diagnostics,
    }
}

/// Refine decimal precision after the host has published normalization events.
/// `trim` is read from the current owner state after those callbacks.
pub fn precision(product: &Normalized, trim: bool) -> Stage<usize> {
    let mut diagnostics = Vec::new();
    let range = product.range;
    let error = if range.is_nan() {
        Some(StageError::NanInteger)
    } else if range.is_infinite() {
        Some(StageError::InfiniteInteger)
    } else if range <= 0.0 {
        Some(StageError::MathDomain)
    } else {
        None
    };
    if let Some(error) = error {
        return Stage {
            result: Err(error),
            diagnostics,
        };
    }
    let order = range.log10().floor() as i32;
    let threshold = 1e-3 * 10_f64.powf(f64::from(order));
    let mut digits = (3 - order).max(0);
    let values = if trim {
        &product.values[..product.values.len().saturating_sub(2)]
    } else {
        &product.values
    };
    if values.is_empty() {
        return Stage {
            result: Err(StageError::EmptyMaximum),
            diagnostics,
        };
    }
    while digits >= 0 {
        let mut rounded = values.to_vec();
        let factor = 10_f64.powf(f64::from(digits));
        let multiplied_factor = weak_cast(&mut diagnostics, factor, product.precision);
        let flags = array_binary(
            &mut rounded,
            multiplied_factor,
            BinaryOperation::Multiply,
            product.precision,
        );
        event(&mut diagnostics, "multiply", flags);
        for v in &mut rounded {
            *v = v.round_ties_even();
        }
        let divided_factor = weak_cast(&mut diagnostics, factor, product.precision);
        let flags = array_binary(
            &mut rounded,
            divided_factor,
            BinaryOperation::Divide,
            product.precision,
        );
        event(&mut diagnostics, "divide", flags);
        let mut flags = ErrorFlags::NONE;
        let mut maximum = 0_f64;
        for (&value, &rounded) in values.iter().zip(&rounded) {
            let difference = binary(BinaryOperation::Subtract, product.precision, value, rounded);
            flags = flags.union(difference.flags);
            if difference.value.is_nan() {
                maximum = f64::NAN;
            } else if !maximum.is_nan() {
                maximum = maximum.max(difference.value.abs());
            }
        }
        event(&mut diagnostics, "subtract", flags);
        if maximum < threshold {
            digits -= 1;
        } else {
            break;
        }
    }
    Stage {
        result: Ok((digits + 1) as usize),
        diagnostics,
    }
}
