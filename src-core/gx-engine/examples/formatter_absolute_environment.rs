//! Probe the pure post-user-absolute formatter phase, with no callbacks in scope.
#[cfg(feature = "test-hooks")]
fn main() {
    use matplotlib_gx_core::{numeric::Precision, solve::axis::logit_array};
    for precision in [Precision::F16, Precision::F32, Precision::F64] {
        for (name, value) in [
            ("finite", 1.3),
            ("zero", 0.),
            ("negative", -1.),
            ("infinite", f64::INFINITY),
            ("snan", f64::from_bits(0x7ff0000000000001)),
        ] {
            for mode in 0..8 {
                let status = matplotlib_gx_numeric_runtime::verify_environment(mode, || {
                    let result = logit_array::absolute_decade(value, precision);
                    assert!(result.result.is_ok());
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
    eprintln!("enable test-hooks");
    std::process::exit(2);
}
