use super::*;

#[test]
fn independent_log2_log10_values_and_flags() {
    run_reference(true);
}

fn run_reference(validate: bool) {
    let reference = include_bytes!("log_cast_reference.bin");
    assert_eq!(reference.len(), 196664 * 19);
    for row in reference.chunks_exact(19) {
        let op = if row[1] == 2 {
            Operation::Log2
        } else {
            Operation::Log10
        };
        let input = u64::from_le_bytes(row[2..10].try_into().unwrap());
        let expected = u64::from_le_bytes(row[10..18].try_into().unwrap());
        let (actual, flags) = match row[0] {
            16 => {
                let mut result = [Float16::from_bits(0)];
                let flags =
                    evaluate_f16(op, &[Float16::from_bits(input as u16)], &mut result).unwrap();
                (u64::from(result[0].to_bits()), flags)
            }
            32 => {
                let mut result = [0_f32];
                let flags = evaluate_f32(op, &[f32::from_bits(input as u32)], &mut result).unwrap();
                (u64::from(result[0].to_bits()), flags)
            }
            _ => {
                let mut result = [0_f64];
                let flags = evaluate_f64(op, &[f64::from_bits(input)], &mut result).unwrap();
                (result[0].to_bits(), flags)
            }
        };
        if validate {
            assert_eq!(
                (actual, flags.bits()),
                (expected, row[18]),
                "precision {} op {} input {input:016x}",
                row[0],
                row[1]
            );
        } else {
            std::hint::black_box((actual, flags));
        }
    }
}

#[test]
#[cfg(feature = "test-hooks")]
fn whole_logarithm_adapter_restores_fenv() {
    for mode in 0..8 {
        let status = runtime::verify_environment(mode, || run_reference(false));
        assert_eq!(status, 0, "mode {mode}");
    }
}
