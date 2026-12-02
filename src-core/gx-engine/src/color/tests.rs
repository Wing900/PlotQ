use super::*;

fn check_limits(actual: (Option<f64>, Option<f64>), expected: (Option<f64>, Option<f64>)) {
    for (a, b) in [(actual.0, expected.0), (actual.1, expected.1)] {
        assert!(a == b || a.is_some_and(f64::is_nan) && b.is_some_and(f64::is_nan),
                "actual {actual:?}, expected {expected:?}");
    }
}

fn check(norm: &ResolvedNorm, input: Sample, expected: f64, mask: bool, integer: bool) {
    let output = norm.map(input);
    let (value, masked) = match output {
        Lookup::Normalized(sample) => {
            assert!(!integer);
            (sample.value, sample.masked)
        }
        Lookup::Index { value, masked } => {
            assert!(integer);
            (value as f64, masked)
        }
    };
    assert_eq!(masked, mask, "{norm:?} {input:?}");
    if mask {
        return;
    }
    let tolerance = if input.precision == Precision::F16 {
        2e-3
    } else if input.precision == Precision::F32 {
        2e-6
    } else {
        2e-14
    };
    assert!(
        value == expected
            || value.is_nan() && expected.is_nan()
            || (value - expected).abs() <= tolerance * expected.abs().max(1.),
        "{norm:?} {input:?}: got {value}, expected {expected}"
    );
}

#[path = "reference_cases.rs"]
mod reference_cases;
