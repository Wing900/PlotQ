//! Complex FixedLocator phase selection retains both source components.
use super::{AxisError, TickBudget, basic::fixed_selection_by};
use crate::numeric::Precision;

/// Select a borrowed complex array's phase/stride without coercing its output.
///
/// Magnitudes use the component storage precision. Absolute/minimum operations
/// suppress floating diagnostics in the source array loop; the native scope
/// also prevents incidental status or errno from leaking into later operations.
pub fn fixed_complex_selection(
    locations: &[[f64; 2]],
    precision: Precision,
    bins: Option<usize>,
    budget: TickBudget,
) -> Result<(usize, usize), AxisError> {
    if precision == Precision::F16 {
        return Err(AxisError::InvalidParameter {
            name: "complex component precision",
        });
    }
    matplotlib_gx_numeric_runtime::scoped_kernel::run(|| {
        fixed_selection_by(locations, bins, budget, |&[real, imaginary]| {
            if precision == Precision::F32 {
                (real as f32).hypot(imaginary as f32) as f64
            } else {
                real.hypot(imaginary)
            }
        })
    })
    .map_err(|_| AxisError::NumericLimit {
        operation: "complex fixed selection environment",
    })?
    .0
}
