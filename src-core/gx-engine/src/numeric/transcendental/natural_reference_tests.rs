use super::*;

fn reference(validate: bool) {
    let active = include_bytes!("natural_log_reference.bin");
    let baseline = include_bytes!("natural_log_system_reference.bin");
    assert_eq!(active.len(), 163869 * 19);
    assert_eq!(baseline.len(), 73742 * 19);
    for bytes in [active.as_slice(), baseline.as_slice()] {
        for row in bytes.as_chunks::<19>().0 {
            let operation = if row[1] == 1 {
                Operation::LnFma32
            } else {
                Operation::Ln
            };
            let input = u64::from_le_bytes(
                row[2..10]
                    .try_into()
                    .unwrap_or_else(|e| panic!("input {e}")),
            );
            let expected = u64::from_le_bytes(
                row[10..18]
                    .try_into()
                    .unwrap_or_else(|e| panic!("expected {e}")),
            );
            let (value, flags) = match row[0] {
                16 => {
                    let mut out = [Float16::from_bits(0)];
                    let f = evaluate_f16(operation, &[Float16::from_bits(input as u16)], &mut out)
                        .unwrap_or_else(|e| panic!("half {e}"));
                    (u64::from(out[0].to_bits()), f)
                }
                32 => {
                    let mut out = [0_f32];
                    let f = evaluate_f32(operation, &[f32::from_bits(input as u32)], &mut out)
                        .unwrap_or_else(|e| panic!("single {e}"));
                    (u64::from(out[0].to_bits()), f)
                }
                _ => {
                    let mut out = [0_f64];
                    let f = evaluate_f64(operation, &[f64::from_bits(input)], &mut out)
                        .unwrap_or_else(|e| panic!("double {e}"));
                    (out[0].to_bits(), f)
                }
            };
            if validate {
                assert_eq!(
                    (value, flags.bits()),
                    (expected, row[18]),
                    "dtype {} mode {} input {input:016x}",
                    row[0],
                    row[1]
                );
            } else {
                std::hint::black_box((value, flags));
            }
        }
    }
}

#[test]
fn natural_log_source_modes_match_independent_oracles() {
    reference(true);
}

#[test]
#[cfg(feature = "test-hooks")]
fn natural_log_whole_adapter_restores_fenv() {
    for mode in 0..8 {
        assert_eq!(
            runtime::verify_environment(mode, || reference(false)),
            0,
            "mode {mode}"
        );
    }
}

#[test]
fn fma_source_mode_rejects_other_storage_before_writing() {
    let mut half = [Float16::from_bits(7)];
    assert_eq!(
        evaluate_f16(Operation::LnFma32, &[Float16::from_bits(0x3c00)], &mut half),
        Err(RuntimeError::Declaration)
    );
    assert_eq!(half[0].to_bits(), 7);
    let mut double = [7.];
    assert_eq!(
        evaluate_f64(Operation::LnFma32, &[1.], &mut double),
        Err(RuntimeError::Declaration)
    );
    assert_eq!(double, [7.]);
}
