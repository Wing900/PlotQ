//! Reference generation: matplotlib-equivalent CPU rendering boundary.
//!
//! The truth image for a request is produced on the CPU with the same
//! frozen quantization as the GPU path: normalize -> quantize -> LUT ->
//! premultiply once. For Agg-external comparison the driver additionally
//! runs the bundled Python `agg_reference.py` (invoked as a subprocess;
//! never imported into the Rust crate) writing a PNG the comparator reads
//! back via the `png` crate.

use crate::candidate::colors::{LutSpec, NormParams, color_of};
use crate::candidate::request::{ImageRequest, Origin};

/// Source texel index Agg picks for one target pixel, per axis.
///
/// Derived from the locked 3.11.2 sources, not fitted:
///
/// * `_image_resample.h` uses `accurate_interpolator_affine_nn` for NEAREST,
///   whose `coordinates()` does `int(...)` -- truncation, and its comment says
///   truncation is required "to match the definitions for nearest-neighbor
///   interpolation".
/// * `span_image_filter_rgba_nn::generate` starts the interpolator at
///   `x + filter_dx_dbl()`, and `agg_span_image_filter.h` initialises the
///   filter offsets to `0.5`, so the sample point is the target pixel CENTRE.
/// * Truncating a centre coordinate picks the RIGHT texel when the centre
///   lands exactly on a boundary. `image.py::_resample` says so explicitly
///   ("When an output pixel falls exactly on the edge between two input
///   pixels, the Agg resampler will use the right input pixel... We want the
///   left input pixel to be chosen instead") and flips both the data and the
///   transform for `interpolation='nearest'` to invert that choice.
///
/// Composing the flip with the truncation gives, in original indexing,
/// `ceil((p + 0.5) * src / dst) - 1`. Measured against the locked baseline on
/// 20 ratios (3->5, 5->3, 7->3, 5->8, 16->8, 100->37, ...) this reproduces
/// Agg's choice exactly, while the previous corner rule `floor(p * src / dst)`
/// disagrees on every non-integer ratio. See `agg_nearest_table` in the tests.
pub fn nearest_source_index(px: u32, src: u32, dst: u32) -> u32 {
    if src == 0 || dst == 0 {
        return 0;
    }
    let centre = (f64::from(px) + 0.5) * f64::from(src) / f64::from(dst);
    let index = centre.ceil() as i64 - 1;
    index.clamp(0, i64::from(src) - 1) as u32
}

/// Render the reference RGBA8 buffer for a request at a target size.
///
/// `target` uses the driver's wgpu orientation `(width, height)`.
/// The result is sRGB-encoded, premultiplied, mapping texel `(j, i)`
/// to pixel `(j, i)` scaled by `image/target` per axis. This is the
/// exact semantic the candidate must reproduce for `InterpMode::Nearest`.
pub fn render_reference_rgba(
    req: &ImageRequest,
    data: &[f32],
    norm: &NormParams,
    target: (u32, u32),
) -> Vec<u8> {
    let (rows, cols) = req.dims;
    let (tcols, trows) = target;
    let mut out = vec![0_u8; (trows * tcols * 4) as usize];
    let flips = req.ordered_extent();
    for py in 0..trows {
        // Upper origin: image row 0 is drawn at the top.
        let src_row = match req.origin {
            Origin::Upper => nearest_source_index(py, rows, trows),
            Origin::Lower => nearest_source_index(trows - 1 - py, rows, trows),
        };
        // A reversed extent mirrors sampling inside the same interval.
        let src_row = if flips.flip_y {
            rows - 1 - src_row
        } else {
            src_row
        };
        for px in 0..tcols {
            let src_col = nearest_source_index(px, cols, tcols);
            let src_col = if flips.flip_x {
                cols - 1 - src_col
            } else {
                src_col
            };
            let v = data[src_row as usize * cols as usize + src_col as usize];
            let mut rgba = color_of(v, norm, &req.lut);
            // Scalar alpha premultiplies the encoded color exactly once,
            // mirroring the shader's single `out = out * alpha`.
            let a = f64::from(req.alpha);
            if a < 1.0 {
                for c in &mut rgba[0..3] {
                    *c = (f64::from(*c) * a).round() as u8;
                }
                rgba[3] = (f64::from(rgba[3]) * a).round() as u8;
            }
            let base = (py * tcols + px) as usize * 4;
            out[base..base + 4].copy_from_slice(&rgba);
        }
    }
    out
}

/// Reference for caller-supplied premultiplied RGBA8 bytes.
///
/// The `Rgba8User` contract has no norm and no LUT: the caller's bytes are
/// the colors. Only sampling and the once-only alpha multiply remain, so
/// this reference is a nearest pick from the supplied buffer followed by
/// one alpha multiply. It exists so the driver can prove a user RGBA8 image
/// round-trips byte-for-byte instead of being silently re-mapped.
pub fn render_reference_rgba8_user(
    req: &ImageRequest,
    pixels: &[u8],
    target: (u32, u32),
) -> Vec<u8> {
    let (rows, cols) = req.dims;
    let (tcols, trows) = target;
    let mut out = vec![0_u8; (trows * tcols * 4) as usize];
    let a = f64::from(req.alpha);
    let flips = req.ordered_extent();
    for py in 0..trows {
        let src_row = match req.origin {
            Origin::Upper => nearest_source_index(py, rows, trows),
            Origin::Lower => nearest_source_index(trows - 1 - py, rows, trows),
        };
        let src_row = if flips.flip_y {
            rows - 1 - src_row
        } else {
            src_row
        };
        for px in 0..tcols {
            let src_col = nearest_source_index(px, cols, tcols);
            let src_col = if flips.flip_x {
                cols - 1 - src_col
            } else {
                src_col
            };
            let s = (src_row as usize * cols as usize + src_col as usize) * 4;
            let d = (py * tcols + px) as usize * 4;
            for i in 0..4 {
                let v = f64::from(pixels[s + i]);
                out[d + i] = if a < 1.0 {
                    (v * a).round() as u8
                } else {
                    pixels[s + i]
                };
            }
        }
    }
    out
}

/// Bilinear sample of the scalar field at continuous texel coordinates.
///
/// Texel centres sit at integers (`u = (p + 0.5) * dims / target - 0.5`),
/// which is the mapping the shader's `data_scale` produces; clamping is
/// clamp-to-edge, matching the shader's `clamp_texel`. NaN neighbours
/// propagate through the weighted sum, so a NaN within one texel of a
/// pixel contaminates that pixel exactly as the GPU 4-tap mix does.
fn bilinear_scalar(u_row: f32, u_col: f32, data: &[f32], rows: u32, cols: u32) -> f32 {
    let fr0 = u_row.floor();
    let fc0 = u_col.floor();
    let ry0 = (fr0 as i32).clamp(0, rows as i32 - 1);
    let ry1 = (fr0 as i32 + 1).clamp(0, rows as i32 - 1);
    let cx0 = (fc0 as i32).clamp(0, cols as i32 - 1);
    let cx1 = (fc0 as i32 + 1).clamp(0, cols as i32 - 1);
    let fy = u_row - fr0;
    let fx = u_col - fc0;
    let at = |r: i32, c: i32| data[r as usize * cols as usize + c as usize];
    let (v00, v10) = (at(ry0, cx0), at(ry0, cx1));
    let (v01, v11) = (at(ry1, cx0), at(ry1, cx1));
    let top = v00 * (1.0 - fx) + v10 * fx;
    let bottom = v01 * (1.0 - fx) + v11 * fx;
    top * (1.0 - fy) + bottom * fy
}

/// Reference for `InterpMode::ScalarBilinearPreCmap`.
///
/// matplotlib's `interpolation_stage='data'` with bilinear interpolates the
/// scalar field, then runs the discrete LUT. At magnifications >= 3 the Agg
/// pipeline degenerates to nearest sampling (measured on the locked 3.11.2
/// baseline: an 8x16 -> 64x32 bilinear 'data' render produces exactly the
/// 8 nearest-bin colours). This reference therefore implements the
/// interpolate-then-quantize semantic, and the driver compares it against the
/// candidate with that geometry caveat recorded rather than hidden.
pub fn render_reference_scalar_bilinear(
    req: &ImageRequest,
    data: &[f32],
    norm: &NormParams,
    target: (u32, u32),
) -> Vec<u8> {
    let (rows, cols) = req.dims;
    let (tcols, trows) = target;
    let mut out = vec![0_u8; (trows * tcols * 4) as usize];
    let flips = req.ordered_extent();
    for py in 0..trows {
        let u_row_raw = (f64::from(py) + 0.5) * f64::from(rows) / f64::from(trows) - 0.5;
        let u_row = match req.origin {
            Origin::Upper => u_row_raw,
            Origin::Lower => f64::from(rows - 1) - u_row_raw,
        };
        let u_row = if flips.flip_y {
            f64::from(rows - 1) - u_row
        } else {
            u_row
        } as f32;
        for px in 0..tcols {
            let u_col_raw = (f64::from(px) + 0.5) * f64::from(cols) / f64::from(tcols) - 0.5;
            let u_col = if flips.flip_x {
                f64::from(cols - 1) - u_col_raw
            } else {
                u_col_raw
            } as f32;
            let v = bilinear_scalar(u_row, u_col, data, rows, cols);
            let rgba = color_of(v, norm, &req.lut);
            let base = (py * tcols + px) as usize * 4;
            out[base..base + 4].copy_from_slice(&rgba);
        }
    }
    out
}

/// Reference for `InterpMode::RgbaBilinearPostCmap`.
///
/// matplotlib's `interpolation_stage='rgba'`: map each texel through norm +
/// LUT first, then interpolate in **premultiplied** RGBA space and
/// demultiply (image.py 3.11.2 lines 538-551). Because the frozen LUT is
/// fully opaque, premultiplication is an identity here and the interpolation
/// runs directly on the encoded bytes, which is what the shader's
/// `TEXEL_MODE_RGBA_LERP` does.
pub fn render_reference_rgba_bilinear(
    req: &ImageRequest,
    data: &[f32],
    norm: &NormParams,
    target: (u32, u32),
) -> Vec<u8> {
    let (rows, cols) = req.dims;
    let (tcols, trows) = target;
    let mapped: Vec<[u8; 4]> = data.iter().map(|v| color_of(*v, norm, &req.lut)).collect();
    let mut out = vec![0_u8; (trows * tcols * 4) as usize];
    let flips = req.ordered_extent();
    for py in 0..trows {
        let u_row_raw = (f64::from(py) + 0.5) * f64::from(rows) / f64::from(trows) - 0.5;
        let u_row = match req.origin {
            Origin::Upper => u_row_raw,
            Origin::Lower => f64::from(rows - 1) - u_row_raw,
        };
        let u_row = if flips.flip_y {
            f64::from(rows - 1) - u_row
        } else {
            u_row
        } as f32;
        let fr0 = u_row.floor();
        let fy = u_row - fr0;
        let ry0 = (fr0 as i32).clamp(0, rows as i32 - 1);
        let ry1 = (fr0 as i32 + 1).clamp(0, rows as i32 - 1);
        for px in 0..tcols {
            let u_col_raw = (f64::from(px) + 0.5) * f64::from(cols) / f64::from(tcols) - 0.5;
            let u_col = if flips.flip_x {
                f64::from(cols - 1) - u_col_raw
            } else {
                u_col_raw
            } as f32;
            let fc0 = u_col.floor();
            let fx = u_col - fc0;
            let cx0 = (fc0 as i32).clamp(0, cols as i32 - 1);
            let cx1 = (fc0 as i32 + 1).clamp(0, cols as i32 - 1);
            let at = |r: i32, c: i32| mapped[r as usize * cols as usize + c as usize];
            let mix = |a: [u8; 4], b: [u8; 4], t: f32| -> [f32; 4] {
                let mut o = [0.0_f32; 4];
                for i in 0..4 {
                    o[i] = f32::from(a[i]) * (1.0 - t) + f32::from(b[i]) * t;
                }
                o
            };
            let top = mix(at(ry0, cx0), at(ry0, cx1), fx);
            let bottom = mix(at(ry1, cx0), at(ry1, cx1), fx);
            let base = (py * tcols + px) as usize * 4;
            for i in 0..4 {
                let v = top[i] * (1.0 - fy) + bottom[i] * fy;
                out[base + i] = v.round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    out
}

/// Build the frozen experiment LUT identical to the Python reference
/// script: bins of a two-stop blue->red ramp plus under/over/bad.
pub fn frozen_ramp_lut(bins: u32) -> LutSpec {
    let n = bins as usize;
    let mut data = Vec::with_capacity((n + 3) * 4);
    for i in 0..n {
        let t = f64::from(i as u32) / f64::from(bins - 1);
        let r = (t * 255.0).round() as u8;
        let b = ((1.0 - t) * 255.0).round() as u8;
        // Fully opaque; premultiplied equals straight here.
        data.extend_from_slice(&[r, 0, b, 255]);
    }
    data.extend_from_slice(&[255, 0, 255, 255]); // under: magenta
    data.extend_from_slice(&[255, 255, 0, 255]); // over: yellow
    data.extend_from_slice(&[0, 0, 0, 0]); // bad: transparent
    LutSpec::from_packed(n, data).unwrap_or_else(|| panic!("frozen lut"))
}

/// Deterministic scalar test field: smooth gradients plus planted NaNs.
///
/// The planted NaN positions exercise the bad color without depending on
/// device float behaviour.
pub fn field(rows: u32, cols: u32, seed: u64) -> Vec<f32> {
    let mut values = Vec::with_capacity((rows * cols) as usize);
    let mut state = seed | 1;
    let mut next = || {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (state >> 33) as f32 / (u32::MAX >> 1) as f32
    };
    for r in 0..rows {
        for c in 0..cols {
            let u = next();
            let v = (f64::from(c) / f64::from(cols.max(1) - 1))
                .mul_add(0.75, f64::from(r) / f64::from(rows.max(1) - 1))
                as f32;
            values.push((u * 0.25 + v * 0.75).clamp(0.0, 1.2));
        }
    }
    // Plant NaNs: a small block near the center and isolated cells.
    if rows > 4 && cols > 4 {
        let cr = rows / 2;
        let cc = cols / 2;
        for r in cr..cr + 1 {
            for c in cc..cc + 2 {
                values[(r * cols + c) as usize] = f32::NAN;
            }
        }
    }
    values
}

/// Deterministic field with deliberate out-of-range and non-finite values.
///
/// `clip` only has observable semantics when values leave `[vmin, vmax]`, and
/// under/over/bad only separate when the data actually contains negatives,
/// values above the top, NaNs and infinities. The smooth `field` stays inside
/// `[0, 1.2]` and plants only NaNs, so it cannot exercise those paths.
pub fn extreme_field(rows: u32, cols: u32) -> Vec<f32> {
    let mut values = Vec::with_capacity((rows * cols) as usize);
    for r in 0..rows {
        for c in 0..cols {
            let idx = (r * cols + c) as usize;
            // Even columns: negatives of increasing size (under side).
            // Odd columns: values above vmax (over side).
            let v = if c % 2 == 0 {
                -(c as f32 + 1.0) * 0.02
            } else {
                1.0 + (c as f32) * 0.05
            };
            values.push(v);
            // Plant the non-finite cases in known cells so a frame diff can
            // be attributed to one value class rather than "some pixel".
            let _ = idx;
        }
    }
    if rows >= 4 && cols >= 4 {
        // Plant the non-finite cases in known cells (row-major, one per row)
        // so a frame diff can be attributed to a value class.
        values[0] = f32::NEG_INFINITY; // under with clip off
        values[cols as usize] = f32::INFINITY; // over with clip off
        values[2 * cols as usize] = f32::NAN; // bad either way
        values[3 * cols as usize] = 0.5; // a legal middle value
    }
    values
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::candidate::request::{DataPath, InterpMode};

    fn req(origin: Origin) -> ImageRequest {
        ImageRequest {
            dims: (4, 6),
            extent: [-0.5, 5.5, -0.5, 3.5],
            origin,
            interp: InterpMode::Nearest,
            path: DataPath::ScalarGpu,
            vmin: Some(0.0),
            vmax: Some(1.0),
            clip: false,
            alpha: 1.0,
            lut: frozen_ramp_lut(8),
        }
    }

    #[test]
    fn frozen_lut_shape() {
        let lut = frozen_ramp_lut(8);
        assert_eq!(lut.bins(), 8);
        // Rows 0..8 are ramp bins; 8/9/10 are under/over/bad sentinels.
        assert_eq!(lut.row(8), [255, 0, 255, 255]);
        assert_eq!(lut.row(9), [255, 255, 0, 255]);
        assert_eq!(lut.row(10), [0, 0, 0, 0]);
    }

    /// The extreme field must actually contain every value class the clip
    /// and under/over paths exist for. A field that stays in range makes
    /// those paths untestable, which is why `clip` was unverified.
    /// The nearest pick rule against the locked 3.11.2 baseline.
    ///
    /// These index sequences were MEASURED, not derived. They are the same
    /// values `scripts/agg_reference.py::probe_nearest_indices` produces on the
    /// locked interpreter and stores in `agg_note.json["nearest_indices"]`,
    /// copied here so the rule is pinned by a unit test that does not need a
    /// Python interpreter. Rendering a 1-row image with distinct opaque colours
    /// per column and reading back which column each output pixel shows is the
    /// external oracle; the corner convention (`floor(p*src/dst)`) is refuted
    /// by every non-integer case below.
    #[test]
    fn agg_nearest_table() {
        // (src, dst, measured source index per destination pixel)
        let cases: &[(u32, u32, &[u32])] = &[
            (3, 5, &[0, 0, 1, 2, 2]),
            (5, 3, &[0, 2, 4]),
            (3, 7, &[0, 0, 1, 1, 1, 2, 2]),
            (7, 3, &[1, 3, 5]),
            (4, 7, &[0, 0, 1, 1, 2, 3, 3]),
            (5, 8, &[0, 0, 1, 2, 2, 3, 4, 4]),
            (8, 5, &[0, 2, 3, 5, 7]),
            (7, 11, &[0, 0, 1, 2, 2, 3, 4, 4, 5, 6, 6]),
            (11, 7, &[0, 2, 3, 5, 7, 8, 10]),
            (3, 2, &[0, 2]),
            (9, 4, &[1, 3, 5, 7]),
            (4, 9, &[0, 0, 1, 1, 1, 2, 2, 3, 3]),
            (13, 5, &[1, 3, 6, 9, 11]),
            (5, 13, &[0, 0, 0, 1, 1, 2, 2, 2, 3, 3, 4, 4, 4]),
            // Integral ratios, where the corner and centre rules coincide.
            (8, 16, &[0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7]),
            (16, 8, &[0, 2, 4, 6, 8, 10, 12, 14]),
            (8, 8, &[0, 1, 2, 3, 4, 5, 6, 7]),
        ];
        for (src, dst, want) in cases {
            assert_eq!(want.len(), *dst as usize, "{src}->{dst}: table width");
            let got: Vec<u32> = (0..*dst)
                .map(|p| nearest_source_index(p, *src, *dst))
                .collect();
            assert_eq!(
                &got, want,
                "{src}->{dst}: measured Agg indices must be reproduced"
            );
        }
    }

    /// The corner rule the code used before must be refuted by the same table,
    /// otherwise the table proves nothing.
    #[test]
    fn corner_rule_is_refuted_by_the_measured_table() {
        let corner = |p: u32, src: u32, dst: u32| -> u32 { (p * src) / dst };
        let disagree: Vec<(u32, u32)> = [(3, 5), (5, 3), (7, 3), (5, 8), (11, 7), (13, 5)]
            .into_iter()
            .filter(|&(src, dst)| {
                (0..dst).any(|p| corner(p, src, dst) != nearest_source_index(p, src, dst))
            })
            .collect();
        assert_eq!(
            disagree.len(),
            6,
            "every listed non-integer ratio must distinguish the rules, got {disagree:?}"
        );
    }

    #[test]
    fn extreme_field_covers_every_value_class() {
        let data = extreme_field(8, 16);
        assert_eq!(data.len(), 8 * 16);
        assert!(data.iter().any(|v| v.is_nan()), "needs a NaN");
        assert!(data.contains(&f32::INFINITY), "needs +Inf");
        assert!(data.contains(&f32::NEG_INFINITY), "needs -Inf");
        assert!(
            data.iter().any(|v| *v < 0.0 && v.is_finite()),
            "needs a finite negative"
        );
        assert!(
            data.iter().any(|v| *v > 1.0 && v.is_finite()),
            "needs a finite over"
        );
        assert!(
            data.iter().any(|v| (0.0..=1.0).contains(v)),
            "needs an in-range value"
        );
    }

    /// Clip must fold infinities onto the bounds on the CPU, exactly as
    /// `np.clip` does, so the two arms agree. With clip off the same values
    /// must reach the under/over sentinels instead.
    #[test]
    fn clip_folds_infinities_and_off_sends_them_to_sentinels() {
        let lut = frozen_ramp_lut(8);
        let on = NormParams {
            vmin: 0.0,
            vmax: 1.0,
            clip: true,
        };
        let off = NormParams {
            vmin: 0.0,
            vmax: 1.0,
            clip: false,
        };
        // +Inf clipped to the top bin, -Inf clipped to the bottom bin.
        assert_eq!(color_of(f32::INFINITY, &on, &lut), lut.row(7));
        assert_eq!(color_of(f32::NEG_INFINITY, &on, &lut), lut.row(0));
        // Unclipped, they are out of range and take the sentinels.
        assert_eq!(color_of(f32::INFINITY, &off, &lut), lut.row(9));
        assert_eq!(color_of(f32::NEG_INFINITY, &off, &lut), lut.row(8));
        // NaN reaches bad either way.
        assert_eq!(color_of(f32::NAN, &on, &lut), lut.row(10));
        assert_eq!(color_of(f32::NAN, &off, &lut), lut.row(10));
    }

    #[test]
    fn reference_upper_flips_against_lower() {
        let data: Vec<f32> = (0..24).map(|i| i as f32 / 24.0).collect();
        let norm = NormParams {
            vmin: 0.0,
            vmax: 1.0,
            clip: false,
        };
        // Target 8 wide, 12 tall under the wgpu `(width, height)` convention.
        let up = render_reference_rgba(&req(Origin::Upper), &data, &norm, (8, 12));
        let lo = render_reference_rgba(&req(Origin::Lower), &data, &norm, (8, 12));
        let (tcols, trows) = (8_usize, 12_usize);
        // Lower is the vertical mirror of Upper: observer at the TOP sees the
        // same texels as Upper's top row when Lower is drawn row-flipped.
        for py in 0..trows {
            for px in 0..tcols {
                let a = &up[(py * tcols + px) * 4..(py * tcols + px) * 4 + 4];
                // Reflect the screen row and flip the sampled image row back.
                let b = &lo
                    [((trows - 1 - py) * tcols + px) * 4..((trows - 1 - py) * tcols + px) * 4 + 4];
                assert_eq!(a, b, "mirror mismatch at screen ({px},{py})");
            }
        }
        // And with distinct rows the orientations must differ overall.
        assert_ne!(up, lo);
    }

    #[test]
    fn field_is_deterministic_with_nans() {
        let a = field(16, 16, 7);
        let b = field(16, 16, 7);
        assert_eq!(a.len(), b.len());
        // `f32::NaN != NaN` under `==`, so compare element-wise and treat
        // NaN-vs-NaN as equal: the planted pattern must reproduce exactly.
        for (x, y) in a.iter().zip(b.iter()) {
            assert!(
                x == y || (x.is_nan() && y.is_nan()),
                "field not deterministic at pair ({x}, {y})"
            );
        }
        assert!(a[16 / 2 * 16 + 16 / 2].is_nan());
        assert!(a[16 / 2 * 16 + 16 / 2 + 1].is_nan());
    }
}
