//! Single-evaluation fused arithmetic shared by independent numeric domains.
use super::{diagnostics::Outcome, float_storage, runtime_status::flags};
use matplotlib_gx_numeric_runtime as runtime;
pub use runtime::RuntimeError;

/// One binary32 fused multiply-add with source flags and exact output widening.
pub fn fma_f32(left: f32, right: f32, addend: f32) -> Result<Outcome, RuntimeError> {
    let mut output = [0_f32];
    let status = runtime::evaluate_fma_f32(&[left], &[right], &[addend], &mut output)?;
    Ok(Outcome {
        value: f64::from_bits(float_storage::widen_single(output[0].to_bits())),
        flags: flags(status),
    })
}

/// One binary64 fused multiply-add with source flags from the same evaluation.
pub fn fma_f64(left: f64, right: f64, addend: f64) -> Result<Outcome, RuntimeError> {
    let mut output = [0_f64];
    let status = runtime::evaluate_fma_f64(&[left], &[right], &[addend], &mut output)?;
    Ok(Outcome {
        value: output[0],
        flags: flags(status),
    })
}

#[cfg(all(test, feature = "test-hooks"))]
mod tests {
    use super::*;

    #[test]
    fn whole_typed_fma_preserves_environment_including_storage_widening() {
        for mode in 0..8 {
            let status = runtime::verify_environment(mode, || {
                let single = fma_f32(f32::from_bits(0x7f800001), 1., 0.).unwrap();
                assert_eq!(single.flags.bits(), 8);
                assert_ne!(single.value.to_bits() & (1_u64 << 51), 0);
                let double = fma_f64(f64::MAX, 2., -f64::MAX).unwrap();
                assert_eq!(double.flags.bits(), 0);
                assert_eq!(double.value.to_bits(), f64::MAX.to_bits());
            });
            assert_eq!(status, 0, "mode {mode}");
        }
    }
}
