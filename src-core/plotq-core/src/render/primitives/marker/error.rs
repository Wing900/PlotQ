//! Typed marker failures. Every rejection names the input class it refused.
//!
//! The vocabulary matches the fill and image primitives: an invalid input is a
//! distinct variant from a resource limit, and neither is a stringly-typed
//! pipeline error. A caller can therefore tell "this marker is outside the
//! supported slice" apart from "this frame asked for more than the device can
//! hold".

use std::fmt;

/// Marker request, precision or resource validation failed.
#[derive(Debug, Clone, PartialEq)]
pub enum MarkerError {
    /// The marker code is outside the supported slice.
    UnsupportedShape {
        /// The marker code that was supplied.
        marker: String,
    },
    /// The size is negative, NaN or infinite.
    InvalidSize {
        /// The size in points squared.
        size: f64,
    },
    /// A position is NaN or infinite.
    NonFinitePosition {
        /// Index of the offending point.
        index: usize,
    },
    /// A style value is outside its legal range.
    InvalidStyle {
        /// Which value failed and why.
        reason: &'static str,
    },
    /// An anchor-local coordinate exceeds the `f32` screen budget.
    PrecisionBudget {
        /// Largest absolute local coordinate in display pixels.
        max_local: f64,
        /// Budget in display pixels.
        budget: f64,
    },
    /// The marker scale `sqrt(s) * dpi / 72` exceeds its `f32` budget.
    SizeBudget {
        /// The scale in display pixels.
        size_px: f64,
        /// Budget in display pixels.
        budget: f64,
    },
    /// The requested capacity exceeds the device limit.
    LimitExceeded {
        /// Resource name.
        resource: &'static str,
        /// Required amount.
        required: u64,
        /// Limit.
        limit: u64,
    },
    /// The handle no longer addresses a live collection.
    StaleHandle,
    /// The same collection appeared twice in one frame.
    DuplicateHandle,
    /// `SceneItem::Marker` and `marker_order` disagree at one ordinal.
    ///
    /// The scene item names the collection the caller asked to paint; the
    /// order list names the collection the renderer would have painted. They
    /// must be the same handle, otherwise a caller asking for A would receive
    /// B with no error.
    OrderMismatch {
        /// Painter ordinal the mismatch was found at.
        ordinal: usize,
        /// Slot the scene item named.
        expected_slot: u32,
        /// Slot the order list named.
        actual_slot: u32,
    },
    /// The frame's marker lists disagree in length.
    OrderLength {
        /// Marker items in the painter order.
        items: usize,
        /// Handles in `marker_order`.
        handles: usize,
        /// Draws in `marker_draws`.
        draws: usize,
    },
    /// The collection has no visible area at this size.
    Empty,
    /// The device reported a validation error while building a pipeline.
    Pipeline(String),
}

impl fmt::Display for MarkerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedShape { marker } => {
                write!(f, "marker {marker:?} is outside the supported slice (o, s, ^)")
            }
            Self::InvalidSize { size } => {
                write!(f, "marker size {size} is not positive and finite")
            }
            Self::NonFinitePosition { index } => {
                write!(f, "marker position {index} is not finite")
            }
            Self::InvalidStyle { reason } => write!(f, "marker style: {reason}"),
            Self::PrecisionBudget { max_local, budget } => write!(
                f,
                "marker local coordinate {max_local} px exceeds the {budget} px budget"
            ),
            Self::SizeBudget { size_px, budget } => {
                write!(f, "marker scale {size_px} px exceeds the {budget} px budget")
            }
            Self::LimitExceeded {
                resource,
                required,
                limit,
            } => write!(f, "marker {resource} needs {required}, limit {limit}"),
            Self::StaleHandle => write!(f, "marker handle does not address a live collection"),
            Self::DuplicateHandle => write!(f, "marker collection appears twice in one frame"),
            Self::OrderMismatch {
                ordinal,
                expected_slot,
                actual_slot,
            } => write!(
                f,
                "marker order {ordinal} names slot {actual_slot}, the scene item names slot {expected_slot}"
            ),
            Self::OrderLength {
                items,
                handles,
                draws,
            } => write!(
                f,
                "marker frame has {items} items, {handles} handles and {draws} draws"
            ),
            Self::Empty => write!(f, "marker collection has no visible area"),
            Self::Pipeline(message) => write!(f, "marker pipeline error: {message}"),
        }
    }
}

impl std::error::Error for MarkerError {}

#[cfg(test)]
mod tests {
    use super::MarkerError;

    #[test]
    fn every_variant_names_its_input_class() {
        let cases = [
            MarkerError::UnsupportedShape {
                marker: "D".into(),
            },
            MarkerError::InvalidSize { size: -1.0 },
            MarkerError::NonFinitePosition { index: 3 },
            MarkerError::InvalidStyle {
                reason: "alpha outside [0, 1]",
            },
            MarkerError::PrecisionBudget {
                max_local: 1.0e7,
                budget: 0.01,
            },
            MarkerError::SizeBudget {
                size_px: 1.0e6,
                budget: 0.01,
            },
            MarkerError::LimitExceeded {
                resource: "instance bytes",
                required: 10,
                limit: 5,
            },
            MarkerError::StaleHandle,
            MarkerError::DuplicateHandle,
            MarkerError::OrderMismatch {
                ordinal: 2,
                expected_slot: 0,
                actual_slot: 1,
            },
            MarkerError::OrderLength {
                items: 2,
                handles: 1,
                draws: 2,
            },
            MarkerError::Empty,
            MarkerError::Pipeline("validation".into()),
        ];
        for case in cases {
            assert!(!case.to_string().is_empty());
        }
    }
}
