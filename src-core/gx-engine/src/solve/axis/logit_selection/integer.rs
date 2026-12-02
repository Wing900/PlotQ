//! Typed integer scalar predicates and their ordered overflow publications.
use crate::{
    numeric::{
        Precision,
        diagnostics::{
            ErrorFlags, OperationEvent, cast_float,
            unary::{UnaryOperation, unary_status},
        },
    },
    solve::range::margin_integer::IntegerPrecision,
};

/// Source NumPy scalar resolution errors for arbitrary-size Python integers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IntegerError {
    /// isfinite cannot select a real loop for an object-sized Python integer.
    UnsupportedFinite,
    /// round cannot select a real rint loop for the doubled Python integer.
    UnsupportedRound,
}

/// One scalar generator item, published before the next source item is read.
#[derive(Clone, Debug)]
pub struct IntegerStage {
    /// Whether the current scalar satisfies the ideal-location predicate.
    pub result: Result<bool, IntegerError>,
    /// Source scalar operations in evaluation order.
    pub diagnostics: Vec<OperationEvent>,
}

fn event(events: &mut Vec<OperationEvent>, name: &'static str, flags: ErrorFlags) {
    if flags != ErrorFlags::NONE {
        events.push(OperationEvent {
            operation: name,
            flags,
            ignored_flags: ErrorFlags::NONE,
        });
    }
}
fn logarithmic_decade(value: i128, precision: Precision, events: &mut Vec<OperationEvent>) -> bool {
    let source = value as f64;
    let working = if precision == Precision::F16 {
        Precision::F32
    } else {
        precision
    };
    let evaluated = working.ln(source);
    let cast = cast_float(evaluated, precision);
    event(
        events,
        "log",
        unary_status(UnaryOperation::Logarithm, working, source, evaluated).union(cast.flags),
    );
    let logarithm = cast.value / 10_f64.ln();
    let rounded = logarithm.round_ties_even();
    (logarithm - rounded).abs() <= 1e-8 + 1e-7 * rounded.abs()
}
fn numpy_decade(
    value: i128,
    storage: IntegerPrecision,
    precision: Precision,
    events: &mut Vec<OperationEvent>,
) -> bool {
    if value == 0 {
        return true;
    }
    let absolute = value.abs();
    if !storage.contains(absolute) {
        event(events, "scalar absolute", ErrorFlags::OVERFLOW);
    }
    logarithmic_decade(storage.wrap(absolute), precision, events)
}

/// Source signed/unsigned scalar arithmetic, using a checked storage declaration.
/// NumPy integer log loops resolve to F16 for 8-bit and F32 for 16-bit storage;
/// callers supply that loop precision separately from integer arithmetic storage.
pub fn numpy_ideal(
    value: i128,
    storage: IntegerPrecision,
    log_precision: Precision,
) -> IntegerStage {
    let value = storage.wrap(value);
    let mut diagnostics = Vec::new();
    if numpy_decade(value, storage, log_precision, &mut diagnostics) {
        return IntegerStage {
            result: Ok(true),
            diagnostics,
        };
    }
    let (complement, flags) = storage.difference_status([value, 1]);
    event(&mut diagnostics, "scalar subtract", flags);
    if numpy_decade(complement, storage, log_precision, &mut diagnostics) {
        return IntegerStage {
            result: Ok(true),
            diagnostics,
        };
    }
    // Every stored integer is close to its rounded integer. Source then computes
    // 2*x again for np.round, so the overflow event must occur twice.
    let doubled = value * 2;
    // The pinned NumPy MSVC scalar loop wraps this int64 minimum case without
    // a multiply warning; the independent oracle distinguishes it from int32.
    let silent_minimum =
        cfg!(all(target_os = "windows", target_env = "msvc")) && value == i128::from(i64::MIN);
    let flags = if storage.contains(doubled) || silent_minimum {
        ErrorFlags::NONE
    } else {
        ErrorFlags::OVERFLOW
    };
    event(&mut diagnostics, "scalar multiply", flags);
    event(&mut diagnostics, "scalar multiply", flags);
    IntegerStage {
        result: Ok(storage.wrap(doubled) == 1),
        diagnostics,
    }
}

fn real_integer(value: i128) -> bool {
    value >= i128::from(i64::MIN) && value <= i128::from(u64::MAX)
}
fn python_decade(value: i128, events: &mut Vec<OperationEvent>) -> Result<bool, IntegerError> {
    if !real_integer(value) {
        return Err(IntegerError::UnsupportedFinite);
    }
    if value == 0 {
        return Ok(true);
    }
    Ok(logarithmic_decade(value.abs(), Precision::F64, events))
}

/// Python integer arithmetic stays unbounded through complement and doubling.
/// Values beyond i128 can be classified as UnsupportedFinite during declaration.
pub fn python_ideal(value: i128) -> IntegerStage {
    let mut diagnostics = Vec::new();
    let result = (|| {
        if python_decade(value, &mut diagnostics)? {
            return Ok(true);
        }
        // The first finite check constrains value to at most 64 bits.
        if python_decade(1 - value, &mut diagnostics)? {
            return Ok(true);
        }
        let doubled = value * 2;
        if !real_integer(doubled) {
            return Err(IntegerError::UnsupportedRound);
        }
        Ok(doubled == 1)
    })();
    IntegerStage {
        result,
        diagnostics,
    }
}
