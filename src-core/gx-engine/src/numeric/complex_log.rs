//! Accepted complex-log source loop with exact component storage transport.
use super::{Precision, complex::Value, diagnostics::ErrorFlags, float_storage, runtime_status};
use matplotlib_gx_numeric_runtime::{self as runtime, RuntimeError};

/// One array operation's values and aggregate diagnostic status.
pub struct Batch {
    /// Complex outputs in source order.
    pub values: Vec<Value>,
    /// Status captured from the same C evaluation.
    pub flags: ErrorFlags,
}

/// Execute the pinned source implementation; no system fallback is selected.
pub fn logarithm(precision: Precision, input: &[Value]) -> Result<Batch, RuntimeError> {
    let implementation = runtime::complex::Implementation::Source;
    let (values, status) = match precision {
        Precision::F32 => {
            let input: Vec<_> = input
                .iter()
                .map(|v| {
                    [
                        float_storage::narrow_single_storage(v.real),
                        float_storage::narrow_single_storage(v.imaginary),
                    ]
                })
                .collect();
            let mut output = vec![[0_f32; 2]; input.len()];
            let status = runtime::complex::log_f32(implementation, &input, &mut output)?;
            let values = output
                .into_iter()
                .map(|v| Value {
                    real: f64::from_bits(float_storage::widen_single(v[0].to_bits())),
                    imaginary: f64::from_bits(float_storage::widen_single(v[1].to_bits())),
                })
                .collect();
            (values, status)
        }
        Precision::F64 => {
            let input: Vec<_> = input.iter().map(|v| [v.real, v.imaginary]).collect();
            let mut output = vec![[0_f64; 2]; input.len()];
            let status = runtime::complex::log_f64(implementation, &input, &mut output)?;
            let values = output
                .into_iter()
                .map(|v| Value {
                    real: v[0],
                    imaginary: v[1],
                })
                .collect();
            (values, status)
        }
        Precision::F16 => return Err(RuntimeError::Declaration),
    };
    Ok(Batch {
        values,
        flags: runtime_status::flags(status),
    })
}

#[cfg(all(test, feature = "test-hooks"))]
mod tests {
    use super::*;
    #[test]
    fn whole_complex_adapter_preserves_storage_and_environment() {
        for mode in 0..8 {
            let status = runtime::verify_environment(mode, || {
                let input = [Value {
                    real: f64::from_bits(float_storage::widen_single(0x7f800123)),
                    imaginary: 1.,
                }];
                let result = logarithm(Precision::F32, &input).unwrap_or_else(|e| panic!("{e:?}"));
                assert_eq!(result.flags, ErrorFlags::INVALID);
                assert!(result.values[0].real.is_nan());
                assert!(result.values[0].imaginary.is_nan());
                let result = logarithm(
                    Precision::F64,
                    &[Value {
                        real: 0.,
                        imaginary: -0.,
                    }],
                )
                .unwrap_or_else(|e| panic!("{e:?}"));
                assert_eq!(result.flags, ErrorFlags::DIVIDE);
                assert_eq!(result.values[0].imaginary.to_bits(), (-0_f64).to_bits());
            });
            assert_eq!(status, 0, "mode {mode}");
        }
    }
}
