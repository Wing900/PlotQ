//! Frozen colormap and normalize semantics shared by the CPU and GPU paths.
//!
//! Mirrors `matplotlib.colors.Normalize.__call__` and `Colormap.__call__` from
//! the locked 3.11.2 baseline:
//!
//! * normalize: `(v - vmin) / (vmax - vmin)`; `vmin == vmax` maps all to 0;
//!   NaN stays NaN and takes the bad colour, never a clamp;
//! * quantize: the normalized value multiplies the bin count `N`; a value equal
//!   to `N` is pulled back to `N - 1`; under/over/bad are decided on the
//!   **pre-truncation** value, then the index truncates toward zero;
//! * the LUT is `N` colour bins plus three sentinel bins (under, over, bad)
//!   read through a constant offset in the shader. Bytes are sRGB-encoded and
//!   premultiplied, which is what the product target stores.

/// Sentinel bins appended after the colour stops.
pub const LUT_EXTRA_BINS: u32 = 3;
/// Smallest supported colour-stop count.
pub const LUT_MIN_BINS: u32 = 2;
/// Largest supported colour-stop count.
pub const LUT_MAX_BINS: u32 = 4096;

/// The frozen discrete lookup table, densely packed RGBA8 rows.
///
/// Rows `0..N` are colour stops, then under, over and bad. Values are
/// sRGB-encoded with premultiplied alpha, ready for the product's
/// encoded-premultiplied target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LutSpec {
    bins: u32,
    data: Vec<u8>,
}

impl LutSpec {
    /// Build from raw packed bytes; the row count follows the length.
    ///
    /// Returns `None` when the bin count is out of range or the payload is not
    /// exactly `(bins + 3) * 4` bytes.
    pub fn from_packed(bins: u32, data: Vec<u8>) -> Option<Self> {
        if !(LUT_MIN_BINS..=LUT_MAX_BINS).contains(&bins) {
            return None;
        }
        if data.len() != (bins as usize + LUT_EXTRA_BINS as usize) * 4 {
            return None;
        }
        Some(Self { bins, data })
    }

    /// Number of colour stops (the LUT's `N`).
    pub fn bins(&self) -> u32 {
        self.bins
    }

    /// Packed bytes, `(bins + 3) * 4` long.
    pub fn packed(&self) -> &[u8] {
        &self.data
    }

    /// Row count of the LUT texture.
    pub fn rows(&self) -> u32 {
        self.bins + LUT_EXTRA_BINS
    }

    /// One RGBA row of a bin or sentinel.
    pub fn row(&self, index: u32) -> [u8; 4] {
        let base = index as usize * 4;
        [
            self.data[base],
            self.data[base + 1],
            self.data[base + 2],
            self.data[base + 3],
        ]
    }

    /// Whether another LUT needs a different texture height.
    pub fn same_rows(&self, other: &Self) -> bool {
        self.rows() == other.rows()
    }

    /// Whether another LUT holds exactly the same packed bytes.
    ///
    /// A norm-only change keeps the same colormap, so the packed rows are
    /// identical and the LUT texture does not need re-uploading.
    pub fn same_bytes(&self, other: &Self) -> bool {
        self.bins == other.bins && self.data == other.data
    }
}

/// Normalize parameters mirroring `matplotlib.colors.Normalize`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NormParams {
    /// Lower bound; already autoscaled by the time it reaches the GPU.
    pub vmin: f64,
    /// Upper bound.
    pub vmax: f64,
    /// Whether out-of-range values clamp instead of taking under/over colours.
    pub clip: bool,
}

impl NormParams {
    /// Scale one scalar with matplotlib semantics.
    ///
    /// `vmin == vmax` maps everything to 0. NaN is preserved so the bad colour
    /// applies. Out-of-range values are kept when `clip` is false so the
    /// under/over bins get their colours; `clip` clamps, which also folds
    /// `+/-Inf` onto the bounds exactly as `np.clip` does.
    pub fn scale1(&self, v: f32) -> f32 {
        if v.is_nan() {
            return f32::NAN;
        }
        let vmin = self.vmin as f32;
        let vmax = self.vmax as f32;
        if vmin == vmax {
            return 0.0;
        }
        let t = (v - vmin) / (vmax - vmin);
        if self.clip { t.clamp(0.0, 1.0) } else { t }
    }

    /// Reciprocal range, or `0.0` for the degenerate `vmin == vmax` case.
    pub fn inv_range(&self) -> f32 {
        if self.vmax > self.vmin {
            (1.0 / (self.vmax - self.vmin)) as f32
        } else {
            0.0
        }
    }
}

/// CPU quantization equal to matplotlib `Colormap.__call__` for floats.
///
/// Order matters: multiply by `N`, pull `xa == N` back to `N - 1`, decide
/// under/over/bad on the pre-truncation value, then truncate. Deciding under
/// after truncation loses small negatives: `t = -0.01` with `bins = 8` gives
/// `xa = -0.08`, which truncates to `0` and would wrongly take bin 0.
pub fn quantize(t: f32, bins: u32, clip: bool) -> u32 {
    let n = i64::from(bins);
    if t.is_nan() {
        // `mask_bad` is applied last and wins over under/over.
        return bins + 2;
    }
    let mut xa = f64::from(t) * f64::from(bins);
    if xa == f64::from(bins) {
        xa = f64::from(bins) - 1.0;
    }
    let mask_under = xa < 0.0;
    let mask_over = xa >= f64::from(bins);
    let index = xa.trunc() as i64;
    if clip {
        return index.clamp(0, n - 1) as u32;
    }
    if mask_under {
        return bins;
    }
    if mask_over {
        return bins + 1;
    }
    index as u32
}

/// Encode one scalar through normalize and LUT into premultiplied sRGB RGBA8.
pub fn color_of(v: f32, norm: &NormParams, lut: &LutSpec) -> [u8; 4] {
    lut.row(quantize(norm.scale1(v), lut.bins(), norm.clip))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Two-stop ramp with distinct under/over/bad sentinels.
    pub(crate) fn ramp_lut(bins: u32) -> LutSpec {
        let mut data = Vec::with_capacity((bins as usize + 3) * 4);
        for i in 0..bins {
            let v = ((i * 255) / (bins - 1).max(1)) as u8;
            data.extend_from_slice(&[v, 0, 255 - v, 255]);
        }
        data.extend_from_slice(&[10, 20, 30, 40]);
        data.extend_from_slice(&[50, 60, 70, 80]);
        data.extend_from_slice(&[200, 210, 220, 0]);
        LutSpec::from_packed(bins, data).unwrap_or_else(|| panic!("ramp lut"))
    }

    fn norm() -> NormParams {
        NormParams {
            vmin: 0.0,
            vmax: 1.0,
            clip: false,
        }
    }

    #[test]
    fn lut_rejects_out_of_range_bins_and_length() {
        assert!(LutSpec::from_packed(1, vec![0; 16]).is_none());
        assert!(LutSpec::from_packed(LUT_MAX_BINS + 1, vec![0; 16]).is_none());
        assert!(LutSpec::from_packed(8, vec![0; 40]).is_none());
        assert!(LutSpec::from_packed(8, vec![0; 44]).is_some());
    }

    #[test]
    fn quantize_decides_under_before_truncation() {
        // -0.01 * 8 = -0.08, which truncates to 0; matplotlib still calls it
        // under because the mask is computed before the cast.
        assert_eq!(quantize(-0.01, 8, false), 8);
        assert_eq!(quantize(-1.0e-6, 8, false), 8);
        assert_eq!(quantize(0.0, 8, false), 0);
    }

    #[test]
    fn quantize_pulls_exact_one_back_and_flags_over() {
        assert_eq!(quantize(1.0, 8, false), 7);
        assert_eq!(quantize(1.0001, 8, false), 9);
        assert_eq!(quantize(f32::INFINITY, 8, false), 9);
        assert_eq!(quantize(f32::NEG_INFINITY, 8, false), 8);
    }

    #[test]
    fn quantize_nan_is_bad() {
        assert_eq!(quantize(f32::NAN, 8, false), 10);
        assert_eq!(quantize(f32::NAN, 8, true), 10);
    }

    #[test]
    fn clip_folds_infinities_onto_the_bounds() {
        let mut n = norm();
        n.clip = true;
        assert_eq!(n.scale1(f32::INFINITY), 1.0);
        assert_eq!(n.scale1(f32::NEG_INFINITY), 0.0);
        assert_eq!(quantize(n.scale1(f32::INFINITY), 8, true), 7);
        assert_eq!(quantize(n.scale1(f32::NEG_INFINITY), 8, true), 0);
    }

    #[test]
    fn degenerate_range_maps_to_bin_zero() {
        let n = NormParams {
            vmin: 0.5,
            vmax: 0.5,
            clip: false,
        };
        assert_eq!(n.scale1(123.0), 0.0);
        assert_eq!(n.inv_range(), 0.0);
        assert_eq!(quantize(n.scale1(123.0), 8, false), 0);
    }

    #[test]
    fn color_of_uses_the_sentinel_rows() {
        let lut = ramp_lut(8);
        assert_eq!(color_of(-1.0, &norm(), &lut), [10, 20, 30, 40]);
        assert_eq!(color_of(2.0, &norm(), &lut), [50, 60, 70, 80]);
        assert_eq!(color_of(f32::NAN, &norm(), &lut), [200, 210, 220, 0]);
    }

    #[test]
    fn every_interior_bin_edge_belongs_to_the_upper_bin() {
        let lut = ramp_lut(8);
        for k in 1..8 {
            let t = k as f32 / 8.0;
            assert_eq!(quantize(t, 8, false), k as u32);
        }
        assert_eq!(color_of(0.0, &norm(), &lut), lut.row(0));
        assert_eq!(color_of(1.0, &norm(), &lut), lut.row(7));
    }
}
