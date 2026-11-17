//! Precision rules and budgets for scalar data on the GPU path.
//!
//! A scalar image stores authoritative values as f32 in a `R32Float`
//! texture. Scientific inputs are commonly f64; the spike's contract is:
//! f64 input is rejected (first version), f32 storage preserves the input
//! exactly, and the normalize multiplication happens in f32 in the shader.
//! The screen-pixel colour budget below is the justification for accepting
//! f32 arithmetic in place of matplotlib's f64 pipeline where differences
//! stay under half a quantisation step.

/// Half a Uint8 quantisation step, the tolerance dominating colour compare.
#[allow(dead_code)] // documented precision budget; consumed by the report
pub const COLOR_TOLERANCE_8BIT: f32 = 0.5;

/// Bilinear mixture weight a floating difference must exceed before it can
/// flip a quantization bin: time `bins`. This yields the error budget used
/// by the comparator when comparing candidate vs reference LUT lookups.
#[allow(dead_code)] // documented precision budget; consumed by the report
pub fn bin_flip_budget(t_diff: f32, bins: u32) -> f32 {
    t_diff * bins as f32
}

/// Upper bound on normalized-coordinate error introduced by f32 storage and
/// f32 lerp arithmetic relative to an f64 pipeline.
///
/// For inputs within `[vmin, vmax]`, the catastrophic case is a value very
/// close to a bin edge `k/N`: `(v - vmin) / (vmax - vmin)` in f32 has
/// relative error ~2^-24; after multiplying by `N` (<= 256 in the frozen
/// LUT) the absolute bin-index error stays below `N * 2^-23`, far under the
/// 0.5 index tolerance a truncation needs to agree. Values within
/// `budget * (vmax - vmin)` of a bin edge may legitimately differ by one bin
/// against an f64 reference; the comparator treats that as review, not
/// failure.
#[allow(dead_code)] // documented precision budget; consumed by the report
pub fn f32_norm_index_error(bins: u32) -> f32 {
    bins as f32 * 2.0f32.powi(-23)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bin_index_error_far_below_half() {
        for bins in [2_u32, 8, 64, 256] {
            assert!(f32_norm_index_error(bins) < 0.5);
        }
        // With the frozen 8-bin LUT, error is negligible.
        assert!(f32_norm_index_error(8) < 1e-5);
    }

    #[test]
    fn tolerance_is_half_step() {
        assert_eq!(COLOR_TOLERANCE_8BIT, 0.5);
    }
}
