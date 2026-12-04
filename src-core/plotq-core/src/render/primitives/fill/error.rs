//! Explicit input, precision and lifecycle failures.
/// Failure before or during fill preparation.
#[derive(Debug, Clone, PartialEq)]
pub enum FillError {
    /// Invalid or unsupported polygon/band/scene input.
    Invalid(&'static str),
    /// A removed, foreign or recycled object handle was supplied.
    StaleHandle,
    /// Pixel error would exceed the declared 0.05 px budget.
    Precision {
        /// Estimated screen-space error in physical pixels.
        error_px: f64,
    },
    /// An allocation would exceed a device or integer-addressing limit.
    Limit(&'static str),
    /// Shader or pipeline creation failed validation.
    Pipeline(String),
}
impl std::fmt::Display for FillError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "fill: {self:?}")
    }
}
impl std::error::Error for FillError {}
