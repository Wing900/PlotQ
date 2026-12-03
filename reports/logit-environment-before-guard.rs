// Recorded 24-case probe before the shared kernel guard; run with test-hooks
// against the complex-spacing implementation in commit 6fe5e2c.
use matplotlib_gx_core::{numeric::{Precision, complex::Value}, solve::axis::logit_complex};
fn main() {
    for (name, values) in [
        ("finite", vec![Value { real: 0.13, imaginary: 0.04 }, Value { real: 0.2, imaginary: 0.3 }]),
        ("zero", vec![Value { real: 0.13, imaginary: 0.0 }, Value { real: 0.0, imaginary: 0.0 }]),
        ("snan", vec![Value { real: 0.13, imaginary: 0.0 }, Value { real: f64::from_bits(0x7ff0000000000001), imaginary: 1.0 }]),
    ] {
        for mode in 0..8 {
            let status = matplotlib_gx_numeric_runtime::verify_environment(mode, || {
                let product = logit_complex::spacing(&values, Precision::F64)
                    .unwrap_or_else(|error| panic!("{error:?}"));
                let _ = logit_complex::sorted(&product.keys, values.len())
                    .unwrap_or_else(|error| panic!("{error:?}"));
            });
            println!("{{\"case\":\"{name}\",\"mode\":{mode},\"status\":{status}}}");
        }
    }
}
