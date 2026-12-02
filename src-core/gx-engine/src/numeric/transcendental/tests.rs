use super::*;
const SCALAR: &[u8] = include_bytes!("half_reference.bin");
const VECTOR: &[u8] = include_bytes!("half_vector_reference.bin");
#[test]
fn exhaustive_half_scalar_results_and_status() {
    assert_eq!(SCALAR.len(), 3 * 65536 * 3);
    for (operation_index, operation) in [Operation::Exp2, Operation::Sinh, Operation::Asinh]
        .into_iter()
        .enumerate()
    {
        for bits in 0..=u16::MAX {
            let index = (operation_index * 65536 + usize::from(bits)) * 3;
            let expected = u16::from_le_bytes([SCALAR[index], SCALAR[index + 1]]);
            let mut output = [Float16::ZERO];
            let status = evaluate_f16(operation, &[Float16::from_bits(bits)], &mut output).unwrap();
            assert_eq!(
                output[0].to_bits(),
                expected,
                "{operation:?} input {bits:04x}"
            );
            assert_eq!(
                status.bits(),
                SCALAR[index + 2],
                "{operation:?} input {bits:04x}"
            );
        }
    }
}
#[test]
fn exhaustive_half_vector_results_and_aggregate_status() {
    let input = (0..=u16::MAX).map(Float16::from_bits).collect::<Vec<_>>();
    let stride = 65536 * 2 + 1;
    assert_eq!(VECTOR.len(), 3 * stride);
    for (operation_index, operation) in [Operation::Exp2, Operation::Sinh, Operation::Asinh]
        .into_iter()
        .enumerate()
    {
        let reference = &VECTOR[operation_index * stride..(operation_index + 1) * stride];
        let mut output = vec![Float16::ZERO; input.len()];
        let status = evaluate_f16(operation, &input, &mut output).unwrap();
        for (index, actual) in output.iter().enumerate() {
            assert_eq!(
                actual.to_bits(),
                u16::from_le_bytes([reference[2 * index], reference[2 * index + 1]]),
                "{operation:?} index {index}"
            );
        }
        assert_eq!(status.bits(), reference[stride - 1], "{operation:?}");
    }
}
#[test]
fn rejected_length_preserves_output() {
    let mut output = [Float16::ONE];
    assert_eq!(
        evaluate_f16(Operation::Exp2, &[], &mut output),
        Err(RuntimeError::Length)
    );
    assert_eq!(output[0], Float16::ONE);
}

#[test]
#[cfg(feature = "test-hooks")]
fn whole_half_adapter_preserves_environment() {
    let input = (0..=u16::MAX).map(Float16::from_bits).collect::<Vec<_>>();
    for mode in 0..8 {
        for operation in [Operation::Exp2, Operation::Sinh, Operation::Asinh] {
            let mut output = vec![Float16::ZERO; input.len()];
            let status = runtime::verify_environment(mode, || {
                evaluate_f16(operation, &input, &mut output).unwrap();
            });
            assert_eq!(status, 0, "mode {mode} operation {operation:?}");
        }
    }
}

#[test]
#[cfg(feature = "test-hooks")]
fn half_error_and_empty_paths_preserve_environment() {
    for mode in 0..8 {
        let status = runtime::verify_environment(mode, || {
            let mut output = [Float16::ONE];
            assert_eq!(
                evaluate_f16(Operation::Sinh, &[], &mut output),
                Err(RuntimeError::Length)
            );
            assert_eq!(
                evaluate_f16(Operation::Sinh, &[], &mut []).unwrap().bits(),
                0
            );
            assert_eq!(output[0].to_bits(), Float16::ONE.to_bits());
        });
        assert_eq!(status, 0, "mode {mode}");
    }
}
#[test]
#[cfg(feature = "test-hooks")]
fn whole_half_adapter_thread_environments_are_independent() {
    std::thread::scope(|scope| {
        for mode in 0..8 {
            scope.spawn(move || {
                let input = (0..=u16::MAX).map(Float16::from_bits).collect::<Vec<_>>();
                let mut output = vec![Float16::ZERO; input.len()];
                for operation in [Operation::Exp2, Operation::Sinh, Operation::Asinh] {
                    assert_eq!(
                        runtime::verify_environment(mode, || {
                            evaluate_f16(operation, &input, &mut output).unwrap();
                        }),
                        0
                    );
                }
            });
        }
    });
}
