use super::*;
use complex::Implementation;

#[test]
fn complex_lengths_empty_and_zero_status_are_checked() {
    for implementation in [Implementation::System, Implementation::Source] {
        let mut output = [[7_f64, 9_f64]];
        assert_eq!(
            complex::log_f64(implementation, &[], &mut output),
            Err(RuntimeError::Length)
        );
        assert_eq!(output, [[7., 9.]]);
        assert_eq!(
            complex::log_f32(implementation, &[], &mut [])
                .unwrap_or_else(|e| panic!("{e:?}"))
                .bits(),
            0
        );
        let status = complex::log_f64(implementation, &[[0., -0.]], &mut output)
            .unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(status.bits(), 1);
        assert_eq!(output[0][0], f64::NEG_INFINITY);
        assert_eq!(output[0][1].to_bits(), (-0_f64).to_bits());
    }
}

#[test]
#[cfg(feature = "test-hooks")]
fn complex_environment_and_errno_are_restored_in_each_thread() {
    let handles: Vec<_> = (0..8)
        .map(|mode| {
            std::thread::spawn(move || {
                let result = verify_environment(mode, || {
                    for implementation in [Implementation::System, Implementation::Source] {
                        for _ in 0..16 {
                            let flags =
                                complex::log_f32(implementation, &[[0., 0.]], &mut [[0.; 2]])
                                    .unwrap_or_else(|e| panic!("{e:?}"));
                            assert_eq!(flags.bits(), 1);
                            let flags = complex::log_f64(
                                implementation,
                                &[[f64::from_bits(0x7ff0000000000001), 1.]],
                                &mut [[0.; 2]],
                            )
                            .unwrap_or_else(|e| panic!("{e:?}"));
                            if matches!(implementation, Implementation::Source) {
                                assert_eq!(flags.bits(), 8);
                            }
                            assert_eq!(
                                complex::log_f64(implementation, &[], &mut [[0.; 2]]),
                                Err(RuntimeError::Length)
                            );
                        }
                    }
                });
                assert_eq!(result, 0);
            })
        })
        .collect();
    for handle in handles {
        handle
            .join()
            .unwrap_or_else(|_| panic!("complex environment thread failed"));
    }
}
