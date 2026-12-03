//! Complex power source loop preserving component storage through the runtime.
use super::{Precision, complex::Value, diagnostics::ErrorFlags, float_storage, runtime_status};
use matplotlib_gx_numeric_runtime::{self as runtime, RuntimeError};

/// Evaluate a same-length batch into caller-owned output, without scalar dispatch inference.
pub fn power(
    precision: Precision,
    input: &[Value],
    exponent: &[Value],
    output: &mut [Value],
) -> Result<ErrorFlags, RuntimeError> {
    if input.len() != exponent.len() || input.len() != output.len() {
        return Err(RuntimeError::Length);
    }
    let status = match precision {
        Precision::F32 => {
            let recover = float_storage::narrow_single_storage;
            let input: Vec<_> = input
                .iter()
                .map(|v| [recover(v.real), recover(v.imaginary)])
                .collect();
            let exponent: Vec<_> = exponent
                .iter()
                .map(|v| [recover(v.real), recover(v.imaginary)])
                .collect();
            let mut result = vec![[0_f32; 2]; output.len()];
            let status = runtime::complex_power::power_f32(&input, &exponent, &mut result)?;
            for (target, value) in output.iter_mut().zip(result) {
                *target = Value {
                    real: f64::from_bits(float_storage::widen_single(value[0].to_bits())),
                    imaginary: f64::from_bits(float_storage::widen_single(value[1].to_bits())),
                };
            }
            status
        }
        Precision::F64 => {
            let input: Vec<_> = input.iter().map(|v| [v.real, v.imaginary]).collect();
            let exponent: Vec<_> = exponent.iter().map(|v| [v.real, v.imaginary]).collect();
            let mut result = vec![[0_f64; 2]; output.len()];
            let status = runtime::complex_power::power_f64(&input, &exponent, &mut result)?;
            for (target, value) in output.iter_mut().zip(result) {
                *target = Value {
                    real: value[0],
                    imaginary: value[1],
                };
            }
            status
        }
        Precision::F16 => return Err(RuntimeError::Declaration),
    };
    Ok(runtime_status::flags(status))
}

#[cfg(test)]
mod tests {
    use super::*;
    include!("complex_power_reference.rs");
    #[test]
    fn independent_complex_power_values_and_status() {
        let mut failures = Vec::new();
        for (index, &(precision, bits, expected)) in CASES.iter().enumerate() {
            let [ar, ai, br, bi, rr, ri] = bits.map(f64::from_bits);
            let mut result = [Value {
                real: 0.,
                imaginary: 0.,
            }];
            let flags = power(
                precision,
                &[Value {
                    real: ar,
                    imaginary: ai,
                }],
                &[Value {
                    real: br,
                    imaginary: bi,
                }],
                &mut result,
            )
            .unwrap_or_else(|error| panic!("complex power failed: {error}"));
            if (
                result[0].real.to_bits(),
                result[0].imaginary.to_bits(),
                flags.bits(),
            ) != (rr.to_bits(), ri.to_bits(), expected)
            {
                failures.push(format!(
                    "{index} {precision:?}: {:016x}/{:016x}/{} expected {:016x}/{:016x}/{expected}",
                    result[0].real.to_bits(),
                    result[0].imaginary.to_bits(),
                    flags.bits(),
                    rr.to_bits(),
                    ri.to_bits()
                ));
            }
        }
        assert!(
            failures.is_empty(),
            "{} failures: {:?}",
            failures.len(),
            &failures[..failures.len().min(20)]
        );
    }
    #[test]
    fn combined_batches_and_invalid_declarations() {
        for precision in [Precision::F32, Precision::F64] {
            let cases: Vec<_> = CASES.iter().filter(|case| case.0 == precision).collect();
            let pair = |bits: &[u64]| Value {
                real: f64::from_bits(bits[0]),
                imaginary: f64::from_bits(bits[1]),
            };
            let input: Vec<_> = cases.iter().map(|case| pair(&case.1[..2])).collect();
            let exponent: Vec<_> = cases.iter().map(|case| pair(&case.1[2..4])).collect();
            let mut result = vec![
                Value {
                    real: 0.,
                    imaginary: 0.
                };
                cases.len()
            ];
            let flags = power(precision, &input, &exponent, &mut result)
                .unwrap_or_else(|error| panic!("complex power failed: {error}"));
            assert_eq!(
                flags.bits(),
                cases.iter().fold(0, |flags, case| flags | case.2)
            );
            for (value, case) in result.iter().zip(&cases) {
                assert_eq!(
                    [value.real.to_bits(), value.imaginary.to_bits()],
                    case.1[4..6]
                );
            }
            let before = result[0].real.to_bits();
            assert!(matches!(
                power(precision, &input[..1], &exponent, &mut result),
                Err(RuntimeError::Length)
            ));
            assert_eq!(result[0].real.to_bits(), before);
            assert_eq!(
                power(precision, &[], &[], &mut [])
                    .unwrap_or_else(|error| panic!("complex power failed: {error}"))
                    .bits(),
                0
            );
        }
        assert!(matches!(
            power(Precision::F16, &[], &[], &mut []),
            Err(RuntimeError::Declaration)
        ));
    }
    #[cfg(feature = "test-hooks")]
    #[test]
    fn whole_power_preserves_environment() {
        for mode in 0..8 {
            let code = runtime::verify_environment(mode, || {
                let input = Value {
                    real: f64::from_bits(float_storage::widen_single(0x7f800123)),
                    imaginary: 0.,
                };
                let mut output = [Value {
                    real: 0.,
                    imaginary: 0.,
                }];
                let status = power(
                    Precision::F32,
                    &[input],
                    &[Value {
                        real: 0.,
                        imaginary: 0.,
                    }],
                    &mut output,
                )
                .unwrap_or_else(|error| panic!("complex power failed: {error}"));
                assert_eq!(status.bits(), 0);
                assert_eq!(output[0].real.to_bits(), 1_f64.to_bits());
                let status = power(
                    Precision::F64,
                    &[Value {
                        real: 0.,
                        imaginary: 0.,
                    }],
                    &[Value {
                        real: -1.,
                        imaginary: 0.,
                    }],
                    &mut output,
                )
                .unwrap_or_else(|error| panic!("complex power failed: {error}"));
                assert_eq!(status.bits(), 8);
            });
            assert_eq!(code, 0, "mode {mode}");
        }
    }
}
