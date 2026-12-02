use super::*;

fn reference(validate: bool) {
    let cases = include_bytes!("../tests/numpy_log_fma_reference.bin");
    for row in cases.as_chunks::<9>().0 {
        let input = u32::from_le_bytes([row[0], row[1], row[2], row[3]]);
        let expected = u32::from_le_bytes([row[4], row[5], row[6], row[7]]);
        let mut output = [0_f32];
        let status = evaluate_f32(
            Operation::LnFma32,
            &[f32::from_bits(input)],
            None,
            &mut output,
        )
        .unwrap_or_else(|error| panic!("native log failed: {error:?}"));
        if validate {
            assert_eq!(
                (output[0].to_bits(), status.bits()),
                (expected, row[8]),
                "input {input:08x}"
            );
        } else {
            std::hint::black_box((output, status));
        }
    }
}

#[test]
fn exact_numpy_fma_log_source_values_and_status() {
    reference(true);
}

#[test]
fn fma_log_rejects_double_without_writing_output() {
    let mut output = [7.];
    assert_eq!(
        evaluate_f64(Operation::LnFma32, &[1.], None, &mut output),
        Err(RuntimeError::Declaration)
    );
    assert_eq!(output, [7.]);
}

#[test]
#[cfg(feature = "test-hooks")]
fn fma_log_restores_environment() {
    for mode in 0..8 {
        assert_eq!(
            verify_environment(mode, || reference(false)),
            0,
            "mode {mode}"
        );
    }
}
