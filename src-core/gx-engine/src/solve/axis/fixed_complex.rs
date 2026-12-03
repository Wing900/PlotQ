//! Fixed-location magnitude reduction with explicit source loop semantics.
//! Source formula: NumPy v2.5.4 loops_unary_complex.dispatch.c.src;
//! its BSD license is retained in gx-numeric-runtime/native/NUMPY-LICENSE.txt.
use super::AxisError;
use crate::numeric::Precision;

/// NumPy complex-absolute loop selected from process and storage metadata.
#[derive(Clone, Copy)]
pub enum ComplexAbsoluteMode {
    /// Scalar libm loop retains floating diagnostics.
    Scalar,
    /// SIMD source formula clears status; fused multiply-add follows the target.
    Simd {
        /// Whether the selected source target fuses the ratio square and one.
        fused: bool,
    },
}

macro_rules! magnitude {
    ($real:expr, $imaginary:expr, $mode:expr) => {{
        let x = ($real).abs();
        let y = ($imaginary).abs();
        match $mode {
            ComplexAbsoluteMode::Scalar => x.hypot(y),
            ComplexAbsoluteMode::Simd { fused } => {
                if x.is_infinite() || y.is_infinite() {
                    x.max(y)
                } else if x.is_nan() || y.is_nan() {
                    x + y
                } else {
                    let larger = x.max(y);
                    let ratio = if larger == 0.0 {
                        0.0
                    } else {
                        x.min(y) / larger
                    };
                    let square = if fused {
                        ratio.mul_add(ratio, 1.0)
                    } else {
                        ratio * ratio + 1.0
                    };
                    square.sqrt() * larger
                }
            }
        }
    }};
}

/// Execute one source absolute/reduction stage. Return its minimum and status.
/// The caller publishes status before reading the next mutable source slice.
pub fn fixed_complex_minimum(
    locations: &[[f64; 2]],
    precision: Precision,
    mode: ComplexAbsoluteMode,
) -> Result<(Option<f64>, u8), AxisError> {
    if precision == Precision::F16 {
        return Err(AxisError::InvalidParameter {
            name: "complex component precision",
        });
    }
    let mut values = Vec::new();
    values
        .try_reserve_exact(locations.len())
        .map_err(|_| AxisError::Allocation {
            operation: "complex fixed magnitudes",
        })?;
    let (values, flags) = matplotlib_gx_numeric_runtime::scoped_kernel::run(|| {
        for &[real, imaginary] in locations {
            values.push(if precision == Precision::F32 {
                magnitude!(real as f32, imaginary as f32, mode) as f64
            } else {
                magnitude!(real, imaginary, mode)
            });
        }
        values
    })
    .map_err(|_| AxisError::NumericLimit {
        operation: "complex absolute environment",
    })?;
    let (minimum, _) = matplotlib_gx_numeric_runtime::scoped_kernel::run(|| {
        values
            .into_iter()
            .reduce(|a, b| if a.is_nan() || a < b { a } else { b })
    })
    .map_err(|_| AxisError::NumericLimit {
        operation: "complex minimum environment",
    })?;
    Ok((
        minimum,
        if matches!(mode, ComplexAbsoluteMode::Scalar) {
            flags.bits()
        } else {
            0
        },
    ))
}
