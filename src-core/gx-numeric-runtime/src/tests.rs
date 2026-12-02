#![allow(clippy::unwrap_used)]
use super::*;
#[test]
fn checked_operands_and_empty_batches() {
    let mut output = [0.; 2];
    assert_eq!(
        evaluate_f64(Operation::Ln, &[1.], None, &mut output),
        Err(RuntimeError::Length)
    );
    assert_eq!(
        evaluate_f64(Operation::Power, &[1., 2.], None, &mut output),
        Err(RuntimeError::Operand)
    );
    assert_eq!(
        evaluate_f64(Operation::Ln, &[1., 2.], Some(&[1., 2.]), &mut output),
        Err(RuntimeError::Operand)
    );
    assert_eq!(
        evaluate_f64(Operation::Ln, &[], None, &mut [])
            .unwrap()
            .bits(),
        0
    );
}
#[test]
fn single_evaluation_reports_operation_status() {
    let mut output = [0.; 3];
    let status = evaluate_f64(Operation::Ln, &[-1., 0., 1.], None, &mut output).unwrap();
    assert!(output[0].is_nan());
    assert_eq!(output[1], f64::NEG_INFINITY);
    assert_eq!(output[2], 0.);
    assert_eq!(status.bits(), 9);
}
#[test]
#[cfg(feature = "test-hooks")]
fn rounding_control_pending_flags_and_errno_survive_success_and_error() {
    for mode in 0..8 {
        for op in [1, 5, 6, 7, 8, 11, 999] {
            assert_eq!(
                crate::ffi::verify_environment(op, mode),
                0,
                "operation {op}, mode {mode}"
            );
        }
    }
}
#[test]
#[cfg(feature = "test-hooks")]
fn floating_environments_are_thread_local() {
    let handles = (0..4)
        .map(|mode| {
            std::thread::spawn(move || {
                for _ in 0..100 {
                    assert_eq!(crate::ffi::verify_environment(6, mode), 0);
                    assert_eq!(crate::ffi::verify_environment(6, mode + 4), 0);
                }
            })
        })
        .collect::<Vec<_>>();
    for handle in handles {
        handle.join().unwrap();
    }
}

#[path = "../tests/reference_cases.rs"]
#[allow(clippy::type_complexity)]
mod reference;
#[test]
fn numpy_exp2_sinh_asinh_values_and_status_match_all_source_layouts() {
    let mut checked = 0;
    for &(precision, code, input, _, count, layout, runs, flags) in reference::CASES {
        let operation = match code {
            6 => Operation::Exp2,
            7 => Operation::Sinh,
            8 => Operation::Asinh,
            _ => continue,
        };
        let (actual, status) = if precision == 32 {
            let input = vec![f32::from_bits(input as u32); count];
            let mut output = vec![0_f32; count];
            let status = evaluate_f32(operation, &input, None, &mut output).unwrap();
            (
                output
                    .iter()
                    .map(|v| u64::from(v.to_bits()))
                    .collect::<Vec<_>>(),
                status,
            )
        } else {
            let input = vec![f64::from_bits(input); count];
            let mut output = vec![0_f64; count];
            let status = evaluate_f64(operation, &input, None, &mut output).unwrap();
            (
                output.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
                status,
            )
        };
        assert_eq!(
            status.bits(),
            flags,
            "f{precision}/{operation:?}/{layout}/{input:x}/{count}"
        );
        let expected = runs
            .iter()
            .flat_map(|&(length, bits)| std::iter::repeat_n(bits, length))
            .collect::<Vec<_>>();
        assert_eq!(
            actual, expected,
            "f{precision}/{operation:?}/{layout}/{input:x}/{count}"
        );
        checked += 1;
    }
    assert_eq!(checked, 2250);
}

#[test]
#[cfg(feature = "test-hooks")]
fn test_trampoline_restores_environment_before_resuming_panic() {
    for mode in 0..8 {
        let outer = crate::verify_environment(mode, || {
            let failure = std::panic::catch_unwind(|| {
                crate::verify_environment((mode + 1) % 8, || panic!("probe unwind"));
            });
            assert!(failure.is_err());
        });
        assert_eq!(outer, 0);
    }
}
