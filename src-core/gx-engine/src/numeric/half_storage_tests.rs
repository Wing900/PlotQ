use super::half_storage::{expand, pack};

#[test]
fn independent_f64_to_half_midpoint_oracle() {
    let reference = include_bytes!("transcendental/half_double_cast_reference.bin");
    assert_eq!(reference.len(), 190476 * 11);
    for row in reference.chunks_exact(11) {
        let input = u64::from_le_bytes(row[..8].try_into().unwrap());
        let (actual, status) = super::half_storage::pack_double(input);
        assert_eq!(
            actual,
            u16::from_le_bytes([row[8], row[9]]),
            "input {input:016x}"
        );
        assert_eq!(status.bits(), row[10], "input {input:016x}");
    }
}

#[test]
fn independent_f32_to_half_midpoint_oracle() {
    let reference = include_bytes!("transcendental/half_cast_reference.bin");
    assert_eq!(reference.len(), 190472 * 7);
    for row in reference.chunks_exact(7) {
        let input = u32::from_le_bytes(row[..4].try_into().unwrap());
        let expected = u16::from_le_bytes([row[4], row[5]]);
        let (actual, status) = pack(input);
        assert_eq!(actual, expected, "input {input:08x}");
        assert_eq!(status.bits(), row[6], "input {input:08x}");
    }
}

#[test]
fn all_half_storage_roundtrips_include_nan_payloads() {
    for bits in 0..=u16::MAX {
        let (actual, status) = pack(expand(bits));
        assert_eq!(actual, bits);
        assert_eq!(status.bits(), 0);
    }
}

#[test]
#[cfg(feature = "test-hooks")]
fn codec_is_independent_of_rounding_and_preserves_fenv() {
    let reference = include_bytes!("transcendental/half_cast_reference.bin");
    for mode in 0..8 {
        let status = matplotlib_gx_numeric_runtime::verify_environment(mode, || {
            for row in reference.chunks_exact(7) {
                let input = u32::from_le_bytes(row[..4].try_into().unwrap());
                let (actual, flags) = pack(input);
                assert_eq!(actual, u16::from_le_bytes([row[4], row[5]]));
                assert_eq!(flags.bits(), row[6]);
            }
            for bits in 0..=u16::MAX {
                assert_eq!(pack(expand(bits)).0, bits);
            }
            let double = include_bytes!("transcendental/half_double_cast_reference.bin");
            for row in double.chunks_exact(11) {
                let input = u64::from_le_bytes(row[..8].try_into().unwrap());
                let (actual, flags) = super::half_storage::pack_double(input);
                assert_eq!(actual, u16::from_le_bytes([row[8], row[9]]));
                assert_eq!(flags.bits(), row[10]);
            }
        });
        assert_eq!(status, 0, "mode {mode}");
    }
}
