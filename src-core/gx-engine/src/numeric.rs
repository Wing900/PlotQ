//! Numeric storage semantics shared by independent solve and color domains.

pub mod diagnostics;
pub mod typed;
pub mod logarithm_mask;
pub mod mask;
pub mod float_string;
pub mod ratio;
pub mod linspace;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
/// Floating-point storage precision for explicit intermediate rounding.
pub enum Precision {
    /// IEEE binary16 source arrays.
    F16,
    /// IEEE binary32 storage.
    F32,
    /// IEEE binary64 storage.
    F64,
}
impl Precision {
    /// Natural logarithm evaluated at the source arithmetic precision.
    pub fn ln(self, value: f64) -> f64 {
        match self {
            Self::F64 => value.ln(),
            Self::F32 => f64::from((value as f32).ln()),
            Self::F16 => self.round(f64::from((value as f32).ln())),
        }
    }
    /// Base-ten logarithm evaluated at the source arithmetic precision.
    pub fn log10(self, value: f64) -> f64 {
        match self {
            Self::F64 => value.log10(),
            Self::F32 => f64::from((value as f32).log10()),
            Self::F16 => self.round(f64::from((value as f32).log10())),
        }
    }
    /// Round one intermediate result to its original storage precision.
    pub fn round(self, value: f64) -> f64 {
        match self {
            Self::F16 => half::f16::from_f64(value).to_f64(),
            Self::F32 => f64::from(value as f32),
            Self::F64 => value,
        }
    }
}

/// IEEE half storage shared by numerical transports.
pub use half::f16 as Float16;

pub mod transcendental;

/// Floating-environment independent binary16 storage conversion.
pub mod half_storage;

#[cfg(test)]
mod half_storage_tests;

/// Exact signaling-preserving float storage widening.
pub mod float_storage;
pub mod integer;
pub mod broadcast;

mod runtime_status;
pub mod fused;

pub mod complex;

pub mod complex_log;

pub mod complex_power;

/// Protect a callback-free native kernel with the shared runtime environment.
pub use matplotlib_gx_numeric_runtime::scoped_kernel::run as scoped_kernel;

/// Thread-bound explicit object-loop status across host number callbacks.
pub use matplotlib_gx_numeric_runtime::object_status::ObjectOperation;

pub mod extension_ops;
