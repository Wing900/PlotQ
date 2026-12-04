//! Precision budget for scalar data on the GPU path.
//!
//! A scalar image stores authoritative values as f32 in an `R32Float` texture.
//! The normalize multiply then runs in f32 in the shader. This module states
//! the error that costs and the half-step colour tolerance that dominates a
//! comparison, so a reviewer can check the claim instead of trusting it.

/// Half a Uint8 quantisation step, the tolerance dominating a colour compare.
pub const COLOR_TOLERANCE_8BIT: f32 = 0.5;

/// Upper bound on the bin-index error of an f32 normalize relative to f64.
///
/// For a value close to a bin edge `k/N`, `(v - vmin) / (vmax - vmin)` in f32
/// carries a relative error near `2^-24`; after multiplying by `N` the absolute
/// index error stays below `N * 2^-23`, far under the 0.5 index tolerance a
/// truncation needs to agree. Values within `budget * (vmax - vmin)` of an edge
/// may legitimately differ by one bin from an f64 reference.
pub fn f32_norm_index_error(bins: u32) -> f32 {
    bins as f32 * 2.0f32.powi(-23)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bin_index_error_stays_far_below_half_a_step() {
        for bins in [2_u32, 8, 64, 256, 4096] {
            assert!(f32_norm_index_error(bins) < 0.5);
        }
        assert!(f32_norm_index_error(4096) < 0.5);
    }

    #[test]
    fn tolerance_is_half_a_step() {
        assert_eq!(COLOR_TOLERANCE_8BIT, 0.5);
    }
}
