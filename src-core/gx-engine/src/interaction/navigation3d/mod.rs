//! Pure camera navigation and ordered event proposals for the standard API facade.
//! No callback, rendering, mutable Figure state or motion coalescing lives here.
mod gesture;
mod limits;
mod rotation;
mod shared;
mod viewport;
pub use viewport::{RectangleZoom, rectangle_zoom, viewport_point};

pub use gesture::{
    GestureEvent, GestureOutcome, GestureState, MouseBindings, NavigationContext,
    NavigationProposal,
};
pub use limits::{AxisConstraint, PanRequest, pan, scale_limits, wheel_zoom, zoom_in_view_basis};
pub use rotation::{OrbitRequest, RotationPolicy, RotationResult, RotationStyle, orbit};
pub use shared::{CameraAction, RangeAction, shared_camera_actions, shared_range_actions};

/// A navigation input or derived value cannot be represented safely.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavigationError {
    /// Nonfinite or invalid numerical declaration.
    Parameter(&'static str),
    /// Result overflow or singular derived operation.
    Numeric,
    /// Ordered events must have strictly increasing sequence numbers.
    EventOrder,
    /// A shared group contains a duplicate view or an invalid identity.
    SharedGroup,
    /// Metadata reservation failed.
    Allocation,
}
impl std::fmt::Display for NavigationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "3D navigation: {self:?}")
    }
}
impl std::error::Error for NavigationError {}

#[cfg(test)]
mod tests;
