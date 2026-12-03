//! Whole complex-spacing environment audit; outputs evidence without hiding failures.
#[cfg(feature = "test-hooks")]
fn main() {
    use matplotlib_gx_core::{
        numeric::{Precision, complex::Value},
        solve::axis::logit_complex,
    };
    let cases = [
        (
            "finite",
            vec![
                Value {
                    real: 0.13,
                    imaginary: 0.04,
                },
                Value {
                    real: 0.2,
                    imaginary: 0.3,
                },
            ],
        ),
        (
            "zero",
            vec![
                Value {
                    real: 0.13,
                    imaginary: 0.,
                },
                Value {
                    real: 0.,
                    imaginary: 0.,
                },
            ],
        ),
        (
            "snan",
            vec![
                Value {
                    real: 0.13,
                    imaginary: 0.,
                },
                Value {
                    real: f64::from_bits(0x7ff0000000000001),
                    imaginary: 1.,
                },
            ],
        ),
    ];
    for (name, values) in cases {
        for precision in [Precision::F32, Precision::F64] {
            let convert = |value: f64| {
                use matplotlib_gx_core::numeric::float_storage::{
                    narrow_single_storage, widen_single,
                };
                if precision == Precision::F64 {
                    value
                } else {
                    let stored = if value.is_nan() {
                        narrow_single_storage(value)
                    } else {
                        value as f32
                    };
                    f64::from_bits(widen_single(stored.to_bits()))
                }
            };
            let values: Vec<_> = values
                .iter()
                .map(|v| Value {
                    real: convert(v.real),
                    imaginary: convert(v.imaginary),
                })
                .collect();
            for mode in 0..8 {
                let status = matplotlib_gx_numeric_runtime::verify_environment(mode, || {
                    let product = logit_complex::spacing(&values, precision)
                        .unwrap_or_else(|error| panic!("{error:?}"));
                    let _ = logit_complex::sorted(&product.keys, values.len())
                        .unwrap_or_else(|error| panic!("{error:?}"));
                    assert!(matches!(
                        logit_complex::sorted(&product.keys, values.len() + 1),
                        Err(logit_complex::SortError::Index)
                    ));
                });
                println!(
                    "{{\"case\":\"{name}\",\"precision\":\"{precision:?}\",\"mode\":{mode},\"status\":{status}}}"
                );
            }
        }
    }
}
#[cfg(not(feature = "test-hooks"))]
fn main() {
    eprintln!("enable test-hooks for the environment audit");
    std::process::exit(2);
}
