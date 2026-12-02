use super::*;

#[test]
fn fused_rounding_cancellation_and_status_are_single_operation() {
    let x32 = f32::from_bits(0x3f800400);
    let y32 = f32::from_bits(0x3f7ff800);
    let mut result32 = [0_f32; 5];
    let flags32 = evaluate_fma_f32(
        &[x32, f32::MAX, f32::from_bits(1), f32::MAX, 0.],
        &[y32, 2., 0.5, 2., f32::INFINITY],
        &[-1., -f32::MAX, 0., 0., 0.],
        &mut result32,
    )
    .unwrap_or_else(|error| panic!("{error:?}"));
    assert_eq!(result32[0].to_bits(), (-2_f32.powi(-26)).to_bits());
    assert_eq!(result32[1], f32::MAX);
    assert_eq!(result32[2].to_bits(), 0);
    assert_eq!(result32[3], f32::INFINITY);
    assert!(result32[4].is_nan());
    assert_eq!(flags32.bits(), 14);
    let mut result64 = [0_f64];
    let x64 = f64::from_bits(0x3ff0000002000000);
    let y64 = f64::from_bits(0x3feffffffc000000);
    assert_eq!(
        evaluate_fma_f64(&[x64], &[y64], &[-1.], &mut result64)
            .unwrap_or_else(|error| panic!("{error:?}"))
            .bits(),
        0
    );
    assert_eq!(result64[0].to_bits(), (-2_f64.powi(-54)).to_bits());
    assert_eq!(
        evaluate_fma_f64(&[f64::MAX], &[2.], &[-f64::MAX], &mut result64)
            .unwrap_or_else(|error| panic!("{error:?}"))
            .bits(),
        0
    );
    assert_eq!(result64[0], f64::MAX);
}

#[test]
fn ternary_lengths_and_empty_output_are_checked() {
    let mut output = [7.];
    for (left, right, addend) in [
        (&[][..], &[1.][..], &[2.][..]),
        (&[1.][..], &[][..], &[2.][..]),
        (&[1.][..], &[2.][..], &[][..]),
    ] {
        assert_eq!(
            evaluate_fma_f64(left, right, addend, &mut output),
            Err(RuntimeError::Length)
        );
        assert_eq!(output, [7.]);
    }
    assert_eq!(
        evaluate_fma_f64(&[], &[], &[], &mut [])
            .unwrap_or_else(|error| panic!("{error:?}"))
            .bits(),
        0
    );
    assert_eq!(
        evaluate_fma_f32(&[], &[], &[], &mut [])
            .unwrap_or_else(|error| panic!("{error:?}"))
            .bits(),
        0
    );
}

#[test]
#[cfg(feature = "test-hooks")]
fn ternary_environment_is_thread_local_and_restored_on_errors() {
    let handles: Vec<_> = (0..8)
        .map(|mode| {
            std::thread::spawn(move || {
                let status = verify_environment(mode, || {
                    let mut result = [0_f64];
                    for _ in 0..32 {
                        assert_eq!(
                            evaluate_fma_f64(&[0.], &[f64::INFINITY], &[1.], &mut result)
                                .unwrap_or_else(|error| panic!("{error:?}"))
                                .bits(),
                            8
                        );
                        assert_eq!(
                            evaluate_fma_f32(&[f32::MAX], &[2.], &[-f32::MAX], &mut [0.])
                                .unwrap_or_else(|error| panic!("{error:?}"))
                                .bits(),
                            0
                        );
                        assert_eq!(
                            evaluate_fma_f64(&[1.], &[], &[1.], &mut result),
                            Err(RuntimeError::Length)
                        );
                    }
                });
                assert_eq!(status, 0, "mode {mode}");
            })
        })
        .collect();
    for handle in handles {
        handle.join().unwrap_or_else(|error| panic!("{error:?}"));
    }
}
