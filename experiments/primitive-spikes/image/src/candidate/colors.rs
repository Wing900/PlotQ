//! Frozen colormap/normalize semantics shared by the CPU and GPU paths.
//!
//! Mirrors `matplotlib.colors.Normalize.__call__` and
//! `Colormap.__call__` from matplotlib 3.11.2 exactly:
//!
//! * normalize: `(v - vmin) / (vmax - vmin)`; `vmin == vmax` maps all to 0;
//!   NaN stays NaN and takes the bad color, never a clamp;
//! * quantize: float in `[0,1]` multiplies the bin count `N`; a value equal
//!   to `N` is pulled back to `N - 1`; the bin index truncates toward zero
//!   ("floor for non-negative"), so under `< 0`, over `>= N`, bad NaN;
//! * the LUT is N color bins plus 3 sentinel bins (under/over/bad) scanned
//!   only through the constant offset in the shader; bytes stored are
//!   sRGB-encoded, premultiplied.

use serde::{Deserialize, Serialize};

/// Sentinel bin offset layout of a [`LutSpec`].
pub const LUT_EXTRA_BINS: usize = 3;

/// Layout indexes of the sentinel bins inside a [`LutSpec`]'s row-major data.
#[allow(dead_code)] // shipped as part of the frozen semantic contract
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sentinel {
    /// Bin index of the `under` color, `N` itself.
    Under,
    /// Bin index of the `over` color, `N + 1`.
    Over,
    /// Bin index of the `bad` color, `N + 2`.
    Bad,
}

impl Sentinel {
    /// Row index of this sentinel bin in the LUT data.
    #[allow(dead_code)] // shipped as part of the frozen semantic contract
    pub fn row(self, bins: usize) -> usize {
        match self {
            Self::Under => bins,
            Self::Over => bins + 1,
            Self::Bad => bins + 2,
        }
    }
}

/// The frozen discrete lookup table, densely packed RGBA8 rows.
///
/// Rows `0..N` are color stops; then under, over, bad. Values are
/// sRGB-encoded with premultiplied alpha, ready for the product's
/// encoded-premultiplied target.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LutSpec {
    bins: usize,
    /// `(bins + 3) * 4` bytes, row-major RGBA.
    data: Vec<u8>,
}

impl LutSpec {
    /// Build from raw packed bytes. The row count is derived from the length.
    pub fn from_packed(bins: usize, data: Vec<u8>) -> Option<Self> {
        if bins < 2 || data.len() != (bins + LUT_EXTRA_BINS) * 4 {
            return None;
        }
        Some(Self { bins, data })
    }

    /// Number of color bins (the LUT's `N`).
    pub fn bins(&self) -> u32 {
        self.bins as u32
    }

    /// Packed bytes, `(bins + 3) * 4` long.
    pub fn packed(&self) -> &[u8] {
        &self.data
    }

    /// Whether the invariant `(bins + 3) * 4 == data.len()` holds.
    pub fn is_valid(&self) -> bool {
        self.bins >= 2 && self.data.len() == (self.bins + LUT_EXTRA_BINS) * 4
    }

    /// One RGBA row of a bin or sentinel.
    pub fn row(&self, index: usize) -> [u8; 4] {
        let base = index * 4;
        [
            self.data[base],
            self.data[base + 1],
            self.data[base + 2],
            self.data[base + 3],
        ]
    }

    /// Upload slice used by drivers staging the LUT into a 2D texture.
    #[allow(dead_code)] // shipped as part of the frozen semantic contract
    pub fn bytes_per_row(&self) -> u32 {
        4
    }
}

/// Normalize parameters mirroring `matplotlib.colors.Normalize`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct NormParams {
    /// Lower bound; already autoscaled by the time reach GPU.
    pub vmin: f64,
    /// Upper bound.
    pub vmax: f64,
    /// Whether out-of-range values clamp to `[0, 1]` instead of taking
    /// under/over colors.
    pub clip: bool,
}

impl NormParams {
    /// Scale one scalar with matplotlib semantics.
    ///
    /// `vmin == vmax` maps everything to 0 (matplotlib fills with 0). NaN is
    /// preserved so the bad color applies. The result is the normalized
    /// float in principle `[0, 1]`, but out-of-range values are kept when
    /// `clip` is false so under/over bins get their colors.
    pub fn scale1(&self, v: f32) -> f32 {
        let vmin = self.vmin as f32;
        let vmax = self.vmax as f32;
        if v.is_nan() {
            return f32::NAN;
        }
        if vmin == vmax {
            return 0.0;
        }
        let t = (v - vmin) / (vmax - vmin);
        if self.clip {
            // matplotlib clips the raw values with `np.clip`, which also
            // folds +/-Inf onto the bounds; only NaN escapes (and is handled
            // above so it still reaches the bad bin).
            return t.clamp(0.0, 1.0);
        }
        t
    }
}

/// CPU-side quantization equal to matplotlib `Colormap.__call__` for floats.
///
/// Order matters and mirrors `colors.py` (3.11.2, `Colormap.__call__`):
/// multiply by `N`, pull `xa == N` back to `N - 1`, decide under/over/bad on
/// the **pre-truncation** value, then truncate. Deciding under after
/// truncation loses small negatives: `t = -0.01` with `bins = 8` gives
/// `xa = -0.08`, which truncates to `0` and would wrongly take bin 0.
pub fn quantize(t: f32, bins: u32, clip: bool) -> u32 {
    let n = bins as i64;
    if t.is_nan() {
        // matplotlib's `mask_bad` is applied last and wins over under/over.
        return (n + 2) as u32;
    }
    let mut xa = f64::from(t) * f64::from(bins);
    if xa == f64::from(bins) {
        xa = f64::from(bins) - 1.0;
    }
    let mask_under = xa < 0.0;
    let mask_over = xa >= f64::from(bins);
    let index = xa.trunc() as i64;
    let index = if clip { index.clamp(0, n - 1) } else { index };
    if clip {
        return index as u32;
    }
    if mask_under {
        return n as u32;
    }
    if mask_over {
        return (n + 1) as u32;
    }
    if index < 0 {
        n as u32
    } else if index >= n {
        (n + 1) as u32
    } else {
        index as u32
    }
}

/// Encode one normalized scalar through LUT to premultiplied sRGB RGBA8.
pub fn color_of(t: f32, norm: &NormParams, lut: &LutSpec) -> [u8; 4] {
    let index = quantize(norm.scale1(t), lut.bins(), false);
    lut.row(index as usize)
}

/// Shared LUT builder used by every module's tests: a two-stop ramp with
/// fixed under/over/bad colors.
#[allow(dead_code)] // cross-module test fixture (visible outside cfg(test) mod)
pub(crate) fn tests_lut(bins: u32) -> LutSpec {
    let bins = bins as usize;
    let mut data = Vec::with_capacity((bins + LUT_EXTRA_BINS) * 4);
    for i in 0..bins {
        let v = (i * 255) / (bins - 1).max(1);
        data.extend_from_slice(&[v as u8, 0, 255 - v as u8, 255]);
    }
    data.extend_from_slice(&[10, 20, 30, 40]);
    data.extend_from_slice(&[50, 60, 70, 80]);
    data.extend_from_slice(&[200, 210, 220, 0]);
    LutSpec::from_packed(bins, data).unwrap_or_else(|| panic!("test lut"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_lut(bins: usize) -> LutSpec {
        let mut data = Vec::with_capacity((bins + LUT_EXTRA_BINS) * 4);
        for i in 0..bins {
            let v = (i * 255) / (bins - 1).max(1);
            data.extend_from_slice(&[v as u8, 0, 255 - v as u8, 255]);
        }
        data.extend_from_slice(&[10, 20, 30, 40]); // under
        data.extend_from_slice(&[50, 60, 70, 80]); // over
        data.extend_from_slice(&[200, 210, 220, 0]); // bad
        LutSpec::from_packed(bins, data).unwrap_or_else(|| panic!("test lut"))
    }

    #[test]
    fn lut_shape_and_sentinels() {
        let lut = make_lut(8);
        assert_eq!(lut.bins(), 8);
        assert_eq!(lut.row(8), [10, 20, 30, 40]);
        assert_eq!(lut.row(9), [50, 60, 70, 80]);
        assert_eq!(lut.row(10), [200, 210, 220, 0]);
        assert!(!LutSpec::from_packed(1, vec![0; 16]).is_some());
    }

    #[test]
    fn quantize_matches_matplotlib_edges() {
        let n = 8;
        // t == 1.0 -> last color bin (matplotlib pulls xa==N to N-1)
        assert_eq!(quantize(1.0, n, false), 7);
        assert_eq!(quantize(0.0, n, false), 0);
        // truncation semantics: 0.124 * 8 = 0.99 -> 0, the same truncate-
        // toward-zero cast matplotlib's astype(int) performs.
        assert_eq!(quantize(0.124, n, false), 0);
        assert_eq!(quantize(0.125, n, false), 1);
        assert_eq!(quantize(0.9, n, false), 7);
        // Small negatives are UNDER in matplotlib, not bin 0: the mask is
        // computed before the int cast (colors.py 3.11.2 line 829). Measured
        // on the locked 3.11.2 baseline: t=-0.01 -> [255,0,255,255].
        assert_eq!(quantize(-0.01, n, false), 8);
        assert_eq!(quantize(-0.1, n, false), 8);
        assert_eq!(quantize(-0.2, n, false), 8);
        assert_eq!(quantize(1.01, n, false), 9);
        assert_eq!(quantize(f32::NAN, n, false), 10);
        // Bin edges on both sides of every interior boundary.
        for i in 1..n {
            let below = (f64::from(i) - 0.001) / f64::from(n);
            let at = f64::from(i) / f64::from(n);
            assert_eq!(quantize(below as f32, n, false), i - 1, "below bin {i}");
            assert_eq!(quantize(at as f32, n, false), i, "at bin {i}");
        }
        // +/-Inf: out of range with clip off, folded onto the bounds with
        // clip on (matplotlib's np.clip also folds infinities).
        assert_eq!(quantize(f32::INFINITY, n, false), 9);
        assert_eq!(quantize(f32::NEG_INFINITY, n, false), 8);
        // clip clamps mid-bins and edge overflow
        assert_eq!(quantize(1.01, n, true), 7);
        assert_eq!(quantize(-0.01, n, true), 0);
        assert_eq!(quantize(f32::INFINITY, n, true), 7);
        assert_eq!(quantize(f32::NEG_INFINITY, n, true), 0);
    }

    #[test]
    fn clip_folds_infinities_like_numpy_clip() {
        let clip = NormParams {
            vmin: 0.0,
            vmax: 1.0,
            clip: true,
        };
        assert_eq!(clip.scale1(f32::INFINITY), 1.0);
        assert_eq!(clip.scale1(f32::NEG_INFINITY), 0.0);
        assert!(clip.scale1(f32::NAN).is_nan());
        let raw = NormParams {
            vmin: 0.0,
            vmax: 1.0,
            clip: false,
        };
        assert_eq!(raw.scale1(f32::INFINITY), f32::INFINITY);
        assert_eq!(raw.scale1(f32::NEG_INFINITY), f32::NEG_INFINITY);
    }

    #[test]
    fn norm_scale_semantics() {
        let norm = NormParams {
            vmin: 0.0,
            vmax: 1.0,
            clip: false,
        };
        assert_eq!(norm.scale1(0.5), 0.5);
        assert!(norm.scale1(f32::NAN).is_nan());
        let degenerate = NormParams {
            vmin: 2.0,
            vmax: 2.0,
            clip: false,
        };
        assert_eq!(degenerate.scale1(2.0), 0.0);
        assert_eq!(degenerate.scale1(9.0), 0.0);
    }

    #[test]
    fn color_of_takes_sentinels() {
        let norm = NormParams {
            vmin: 0.0,
            vmax: 1.0,
            clip: false,
        };
        let lut = make_lut(8);
        assert_eq!(color_of(0.5, &norm, &lut), lut.row(4));
        // Any negative normalized value is under (measured on 3.11.2).
        assert_eq!(color_of(-0.1, &norm, &lut), lut.row(8));
        assert_eq!(color_of(-0.01, &norm, &lut), lut.row(8));
        assert_eq!(color_of(-0.3, &norm, &lut), lut.row(8));
        assert_eq!(color_of(1.1, &norm, &lut), lut.row(9));
        assert_eq!(color_of(f32::NAN, &norm, &lut), lut.row(10));
    }
}
