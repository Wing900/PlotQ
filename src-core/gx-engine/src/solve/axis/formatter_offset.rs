//! Offset selection split before the owner's late threshold read.
//! Independent module under acceptance; not yet wired to source methods.
use crate::numeric::{
    Precision,
    diagnostics::{BinaryOperation, ErrorFlags, OperationEvent, binary},
};

/// Pre-threshold product for a single offset selection invocation.
#[derive(Clone, Copy, Debug)]
pub enum Candidate {
    /// The source assigns integer zero without reading the threshold.
    Zero,
    /// Remaining scalar arithmetic, after diagnostic callbacks can change threshold.
    Magnitude {
        /// Largest visible absolute location.
        maximum: f64,
        /// Selected decimal boundary.
        exponent: i32,
        /// Common sign of visible locations.
        sign: f64,
    },
}

/// Ordered scalar events plus a finite candidate or an exhausted IEEE search.
#[derive(Clone, Debug)]
pub struct CandidateStage {
    /// None means the source search cannot distinguish the floating bounds.
    pub candidate: Option<Candidate>,
    /// Events are published before the owner reads its threshold.
    pub diagnostics: Vec<OperationEvent>,
}

/// Final offset product, published only after its scalar operations succeed.
#[derive(Clone, Debug)]
pub struct OffsetStage {
    /// Scalar value; zero from the early/threshold branch is an integer in Python.
    pub value: f64,
    /// True marks the NumPy scalar multiplication branch, including a zero result.
    pub numpy_scalar: bool,
    /// Events precede owner assignment.
    pub diagnostics: Vec<OperationEvent>,
}

#[derive(Default)]
struct Operations {
    events: Vec<OperationEvent>,
}
impl Operations {
    fn event(&mut self, operation: &'static str, flags: ErrorFlags) {
        if flags != ErrorFlags::NONE {
            self.events.push(OperationEvent {
                operation,
                flags,
                ignored_flags: ErrorFlags::NONE,
            });
        }
    }
    fn power(&mut self, exponent: i32) -> f64 {
        let value = 10_f64.powf(f64::from(exponent));
        let flags = if value.is_infinite() {
            ErrorFlags::OVERFLOW
        } else if value.abs() < f64::MIN_POSITIVE {
            ErrorFlags::UNDERFLOW
        } else {
            ErrorFlags::NONE
        };
        self.event("scalar power", flags);
        value
    }
    fn binary(
        &mut self,
        operation: BinaryOperation,
        name: &'static str,
        left: f64,
        right: f64,
    ) -> f64 {
        let outcome = binary(operation, Precision::F64, left, right);
        self.event(name, outcome.flags);
        outcome.value
    }
    fn floor(&mut self, left: f64, right: f64) -> f64 {
        let outcome = binary(BinaryOperation::Divide, Precision::F64, left, right);
        self.event("scalar floor_divide", outcome.flags);
        if outcome.value.is_finite() && right.is_finite() && right != 0.0 {
            super::locator::floor_div_mod(left, right).map_or(f64::NAN, |pair| pair.0)
        } else {
            outcome.value.floor()
        }
    }
    fn quotient(&mut self, left: f64, exponent: i32) -> f64 {
        let scale = self.power(exponent);
        self.floor(left, scale)
    }
}

/// Select the source decimal boundary without reading offset_threshold.
pub fn candidate(locations: &[f64], view: [f64; 2]) -> CandidateStage {
    let [mut low, mut high] = view;
    if high < low {
        std::mem::swap(&mut low, &mut high);
    }
    let mut minimum = f64::INFINITY;
    let mut maximum = f64::NEG_INFINITY;
    for &value in locations {
        if value >= low && value <= high {
            minimum = minimum.min(value);
            maximum = maximum.max(value);
        }
    }
    extrema(minimum, maximum)
}

/// Select from a previously prepared visibility product, without comparing twice.
pub fn candidate_visible(locations: &[f64]) -> CandidateStage {
    let minimum = locations.iter().copied().fold(f64::INFINITY, f64::min);
    let maximum = locations.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    extrema(minimum, maximum)
}

fn extrema(minimum: f64, maximum: f64) -> CandidateStage {
    if minimum == f64::INFINITY || minimum == maximum || (minimum <= 0.0 && maximum >= 0.0) {
        return CandidateStage {
            candidate: Some(Candidate::Zero),
            diagnostics: Vec::new(),
        };
    }
    let sign = 1_f64.copysign(minimum);
    let small = minimum.abs().min(maximum.abs());
    let large = minimum.abs().max(maximum.abs());
    if !large.is_finite() || small == large {
        return CandidateStage {
            candidate: None,
            diagnostics: Vec::new(),
        };
    }
    let top = large.log10().ceil() as i32;
    let mut ops = Operations::default();
    let mut boundary = None;
    for exponent in (-324..=top).rev() {
        if ops.quotient(small, exponent) != ops.quotient(large, exponent) {
            boundary = Some(exponent + 1);
            break;
        }
    }
    if let Some(mut exponent) = boundary {
        let scale = ops.power(exponent);
        let ratio = ops.binary(
            BinaryOperation::Divide,
            "scalar divide",
            large - small,
            scale,
        );
        if ratio <= 1e-2 {
            boundary = None;
            for trial in (-324..=top).rev() {
                let upper = ops.quotient(large, trial);
                let lower = ops.quotient(small, trial);
                if ops.binary(BinaryOperation::Subtract, "scalar subtract", upper, lower) > 1.0 {
                    boundary = Some(trial + 1);
                    break;
                }
            }
            if let Some(selected) = boundary {
                exponent = selected;
            } else {
                return CandidateStage {
                    candidate: None,
                    diagnostics: ops.events,
                };
            }
        }
        CandidateStage {
            candidate: Some(Candidate::Magnitude {
                maximum: large,
                exponent,
                sign,
            }),
            diagnostics: ops.events,
        }
    } else {
        CandidateStage {
            candidate: None,
            diagnostics: ops.events,
        }
    }
}

/// Evaluate the late threshold and repeated source scalar operations.
pub fn finish(candidate: Candidate, threshold: i32) -> OffsetStage {
    let Candidate::Magnitude {
        maximum,
        exponent,
        sign,
    } = candidate
    else {
        return OffsetStage {
            value: 0.0,
            numpy_scalar: false,
            diagnostics: Vec::new(),
        };
    };
    let mut ops = Operations::default();
    let digits = ops.quotient(maximum, exponent);
    let required = 10_f64.powf(f64::from(threshold) - 1.0);
    if digits.is_nan() || digits < required {
        return OffsetStage {
            value: 0.0,
            numpy_scalar: false,
            diagnostics: ops.events,
        };
    }
    let digits = ops.quotient(maximum, exponent);
    let signed = ops.binary(BinaryOperation::Multiply, "scalar multiply", sign, digits);
    let scale = ops.power(exponent);
    let value = ops.binary(BinaryOperation::Multiply, "scalar multiply", signed, scale);
    OffsetStage {
        value,
        numpy_scalar: true,
        diagnostics: ops.events,
    }
}
