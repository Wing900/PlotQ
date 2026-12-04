//! Typed ordering failures.
use std::fmt;

/// Typed failures from [`super::plan_order`].
///
/// Validation stops at the first offending entry in input order. Callers must
/// handle the error instead of drawing an unvalidated or partial order.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum OrderError {
    /// Two entries share one slot, so the plan cannot be applied.
    DuplicateSlot {
        /// Slot value seen more than once.
        slot: u32,
    },
    /// A zorder is NaN or infinite.
    NonFiniteZOrder {
        /// Slot carrying the rejected value.
        slot: u32,
        /// Rejected zorder.
        zorder: f64,
    },
    /// The frame has more entries than the `u32` slot space can address.
    EntryCountExceeded {
        /// Entry count in the frame.
        count: usize,
        /// Maximum addressable entry count.
        limit: usize,
    },
}

impl fmt::Display for OrderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateSlot { slot } => {
                write!(f, "draw order has duplicate slot {slot}")
            }
            Self::NonFiniteZOrder { slot, zorder } => {
                write!(f, "draw order slot {slot} has non-finite zorder {zorder}")
            }
            Self::EntryCountExceeded { count, limit } => {
                write!(f, "draw order has {count} entries, limit {limit}")
            }
        }
    }
}

impl std::error::Error for OrderError {}
