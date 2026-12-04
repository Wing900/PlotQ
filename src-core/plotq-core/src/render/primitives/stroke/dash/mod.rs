//! Dash parameters, validation, unit conversion and cache keys.
//!
//! The authoritative semantics are Matplotlib 3.11.2 / Agg:
//! - pattern and offset are supplied in typographic points;
//! - `lines.scale_dashes=True` multiplies both by the line width before the
//!   backend converts points to pixels with `dpi / 72`;
//! - odd patterns are repeated once;
//! - negative offsets are normalized modulo the pattern period by
//!   `Line2D._get_dash_pattern`, so they use floor-mod semantics rather than
//!   their absolute value;
//! - pattern lengths must be finite, non-negative and not all zero;
//! - each finite subpath restarts the phase at zero.
//!
//! This module only owns CPU-side values. GPU scan/tessellation lives in
//! `dash::resources` and `dash.wgsl`.

use crate::model::Revision;

use super::round_geometry::{arc_segments_for_half_width, cap_vertex_stride, join_vertex_stride};
use super::{LineCap, LineError, LineJoin};

mod buffers;
mod cache;
mod encoding;
pub(crate) mod pipeline;
pub(crate) mod resources;

pub(crate) use resources::DashPending;

/// Maximum number of on/off intervals accepted after odd-pattern expansion.
///
/// Matplotlib accepts arbitrary pattern lengths. The first GPU revision keeps
/// the uniform/shader layout fixed and rejects longer patterns explicitly
/// instead of truncating them.
pub const MAX_DASH_INTERVALS: usize = 16;

/// Default maximum generated dash vertices per line (64 MiB at `vec2<f32>`).
pub const MAX_DASH_VERTICES: u64 = 8_000_000;

/// Default maximum conservative screen-space path length for one line.
pub const MAX_DASH_SCREEN_LENGTH_PX: f64 = 1_000_000.0;

/// Default maximum conservative phase-error estimate in pixels.
pub const MAX_DASH_PHASE_ERROR_PX: f64 = 0.05;

fn invalid(name: &'static str) -> LineError {
    LineError::InvalidConfiguration { name }
}

/// Validated dash pattern and dash-specific stroke choices.
///
/// Values are stored in points. `pattern` is already expanded to an even
/// number of alternating on/off intervals; `interval_count` is therefore even.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LineDash {
    intervals_points: [f64; MAX_DASH_INTERVALS],
    interval_count: u8,
    offset_points: f64,
    offset_period_points: f64,
    device_bounded: bool,
    cap: LineCap,
    join: LineJoin,
    miter_limit: f32,
}

impl LineDash {
    /// Validate and normalize one dash request.
    ///
    /// `pattern` contains alternating on/off lengths in points. An odd-length
    /// pattern is repeated once for rendering, matching the `test_odd_dashes`
    /// equivalence. Offsets are normalized by the original pattern sum, as
    /// `Line2D._get_dash_pattern` does before Agg sees the pattern. Negative,
    /// non-finite, empty or all-zero patterns are rejected.
    pub fn new(
        pattern: &[f64],
        offset_points: f64,
        cap: LineCap,
        join: LineJoin,
        miter_limit: f32,
    ) -> Result<Self, LineError> {
        if pattern.is_empty() {
            return Err(invalid("dash pattern"));
        }
        if !offset_points.is_finite() {
            return Err(invalid("dash offset"));
        }
        if !miter_limit.is_finite() || miter_limit < 1.0 {
            return Err(invalid("dash miter_limit"));
        } else if pattern.len() > MAX_DASH_INTERVALS {
            return Err(LineError::LimitExceeded {
                resource: "dash intervals",
                required: pattern.len() as u64,
                limit: MAX_DASH_INTERVALS as u64,
            });
        }
        let expanded_len = if pattern.len().is_multiple_of(2) {
            pattern.len()
        } else {
            pattern
                .len()
                .checked_mul(2)
                .ok_or(LineError::LimitExceeded {
                    resource: "dash intervals",
                    required: u64::MAX,
                    limit: MAX_DASH_INTERVALS as u64,
                })?
        };
        if expanded_len > MAX_DASH_INTERVALS {
            return Err(LineError::LimitExceeded {
                resource: "dash intervals",
                required: expanded_len as u64,
                limit: MAX_DASH_INTERVALS as u64,
            });
        }
        let mut intervals = [0.0_f64; MAX_DASH_INTERVALS];
        let mut any_positive = false;
        let mut original_period_points = 0.0_f64;
        for (index, slot) in intervals.iter_mut().enumerate().take(expanded_len) {
            let value = pattern[index % pattern.len()];
            if !value.is_finite() || value < 0.0 {
                return Err(invalid("dash pattern value"));
            }
            if index < pattern.len() {
                original_period_points += value;
            }
            any_positive |= value > 0.0;
            *slot = value;
        }
        if !any_positive || !original_period_points.is_finite() || original_period_points <= 0.0 {
            return Err(invalid("dash pattern period"));
        }
        Ok(Self {
            intervals_points: intervals,
            interval_count: u8::try_from(expanded_len).map_err(|_| LineError::LimitExceeded {
                resource: "dash intervals",
                required: expanded_len as u64,
                limit: MAX_DASH_INTERVALS as u64,
            })?,
            offset_points,
            offset_period_points: original_period_points,
            device_bounded: false,
            cap,
            join,
            miter_limit,
        })
    }

    /// Use actual device/index capacity instead of legacy fixed geometry caps.
    ///
    /// The renderer supplies limits at prepare; float phase-error checks remain.
    /// This additive opt-in leaves existing native entrypoints unchanged.
    pub fn with_device_limits(mut self) -> Self {
        self.device_bounded = true;
        self
    }

    /// Borrow the expanded on/off interval lengths in points.
    pub fn intervals_points(&self) -> &[f64] {
        &self.intervals_points[..usize::from(self.interval_count)]
    }

    /// Number of expanded on/off intervals (always even).
    pub fn interval_count(&self) -> usize {
        usize::from(self.interval_count)
    }

    /// Offset in points. The sign is preserved for callers; scaling applies
    /// Python's positive modulo against the original pattern period.
    pub fn offset_points(&self) -> f64 {
        self.offset_points
    }

    /// Dash-specific cap style.
    pub fn cap(&self) -> LineCap {
        self.cap
    }

    /// Dash-specific join style.
    pub fn join(&self) -> LineJoin {
        self.join
    }

    /// Dash-specific miter limit.
    pub fn miter_limit(&self) -> f32 {
        self.miter_limit
    }

    /// Convert points to screen pixels and derive exact per-interval prefixes.
    ///
    /// `width_points` is the same width used by the solid path. The conversion
    /// matches `_scale_dashes` followed by Agg's `dpi / 72` scaling. Each
    /// interval is checked against a 0.01 px f32 encoding budget; the period
    /// and offset must remain representable.
    pub(crate) fn scale(
        &self,
        width_points: f64,
        dpi: f64,
        half_width_px: f32,
    ) -> Result<ScaledDash, LineError> {
        if !width_points.is_finite() || width_points <= 0.0 {
            return Err(invalid("width_points"));
        }
        if !dpi.is_finite() || dpi <= 0.0 {
            return Err(invalid("dpi"));
        }
        let factor = width_points * dpi / 72.0;
        if !factor.is_finite() || factor <= 0.0 {
            return Err(invalid("dash scale"));
        }
        let mut intervals_px = [0.0_f32; MAX_DASH_INTERVALS];
        let mut prefix_px = [0.0_f32; MAX_DASH_INTERVALS + 1];
        let mut period_f64 = 0.0_f64;
        for index in 0..self.interval_count() {
            let value = self.intervals_points[index] * factor;
            if !value.is_finite() || value < 0.0 {
                return Err(invalid("dash pattern value"));
            }
            let encoded = value as f32;
            if !encoded.is_finite() || (f64::from(encoded) - value).abs() > 0.01 {
                return Err(LineError::PrecisionBudgetExceeded {
                    error_px: (f64::from(encoded) - value).abs(),
                    budget_px: 0.01,
                });
            }
            period_f64 += value;
            intervals_px[index] = encoded;
            prefix_px[index + 1] = period_f64 as f32;
        }
        if !period_f64.is_finite() || period_f64 <= 0.0 {
            return Err(invalid("dash pattern period"));
        }
        let period_px = period_f64 as f32;
        if !period_px.is_finite() || period_px <= 0.0 {
            return Err(LineError::PrecisionBudgetExceeded {
                error_px: f64::INFINITY,
                budget_px: 0.01,
            });
        }
        // Matplotlib normalizes the unscaled offset with Python's positive
        // modulo (`-2 % 9 == 7`) against the original pattern sum before Agg
        // sees it. Scaling by a positive factor preserves that phase, so
        // floor-mod on the scaled value is equivalent. An odd pattern is
        // repeated for rendering, so its expanded period is twice the original
        // period; offset normalization must stay on the original period.
        let offset_px = self.offset_points * factor;
        if !offset_px.is_finite() {
            return Err(invalid("dash offset"));
        }
        let offset_period_px = self.offset_period_points * factor;
        if !offset_period_px.is_finite() || offset_period_px <= 0.0 {
            return Err(LineError::PrecisionBudgetExceeded {
                error_px: f64::INFINITY,
                budget_px: 0.01,
            });
        }
        let offset_phase_f64 = offset_px.rem_euclid(offset_period_px);
        let offset_phase_px = offset_phase_f64 as f32;
        if !offset_phase_px.is_finite() || offset_phase_px < 0.0 {
            return Err(LineError::PrecisionBudgetExceeded {
                error_px: f64::INFINITY,
                budget_px: 0.01,
            });
        }
        let arc_segments = arc_segments_for_half_width(f64::from(half_width_px))?.max(16);
        Ok(ScaledDash {
            intervals_px,
            prefix_px,
            interval_count: u32::from(self.interval_count),
            period_px,
            offset_phase_px,
            arc_segments,
            cap: self.cap,
            join: self.join,
            miter_limit: self.miter_limit,
            vertex_limit: MAX_DASH_VERTICES,
            screen_limit: MAX_DASH_SCREEN_LENGTH_PX,
        })
    }
}

/// Resolved dash values in screen pixels for one view and line width.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ScaledDash {
    pub(crate) intervals_px: [f32; MAX_DASH_INTERVALS],
    pub(crate) prefix_px: [f32; MAX_DASH_INTERVALS + 1],
    pub(crate) interval_count: u32,
    pub(crate) period_px: f32,
    pub(crate) offset_phase_px: f32,
    pub(crate) arc_segments: u32,
    pub(crate) cap: LineCap,
    pub(crate) join: LineJoin,
    pub(crate) miter_limit: f32,
    pub(crate) vertex_limit: u64,
    pub(crate) screen_limit: f64,
}

impl ScaledDash {
    /// Conservative generated-vertex upper bound for one line.
    ///
    /// The phase scan stores values modulo the period, so the estimated error
    /// depends on the number of scan chunks rather than total path length.
    /// The capacity bound uses the cached data-space path length and the
    /// maximum absolute axis scale; it is intentionally conservative and
    /// returns a typed error instead of risking an out-of-bounds write.
    pub(crate) fn vertex_bound(
        self,
        point_count: usize,
        run_count: usize,
        data_total_length: f64,
        scale: [f64; 2],
    ) -> Result<u64, LineError> {
        let max_scale = scale[0].abs().max(scale[1].abs());
        if !max_scale.is_finite() || !data_total_length.is_finite() {
            return Err(LineError::PrecisionBudgetExceeded {
                error_px: f64::INFINITY,
                budget_px: MAX_DASH_PHASE_ERROR_PX,
            });
        }
        let screen_length = data_total_length * max_scale;
        if !screen_length.is_finite() {
            return Err(LineError::PrecisionBudgetExceeded {
                error_px: f64::INFINITY,
                budget_px: MAX_DASH_PHASE_ERROR_PX,
            });
        }
        if screen_length > self.screen_limit {
            return Err(LineError::LimitExceeded {
                resource: "dash screen length",
                required: screen_length.ceil() as u64,
                limit: self.screen_limit as u64,
            });
        }
        let chunks = ((point_count.saturating_add(255)) / 256) as f64 + 8.0;
        let segment_rounding = if self.screen_limit == f64::MAX {
            screen_length * 2.0
        } else {
            0.0
        };
        let phase_error =
            f64::from(f32::EPSILON) * (chunks * f64::from(self.period_px) * 2.0 + segment_rounding);
        if !phase_error.is_finite() || phase_error > MAX_DASH_PHASE_ERROR_PX {
            return Err(LineError::PrecisionBudgetExceeded {
                error_px: phase_error,
                budget_px: MAX_DASH_PHASE_ERROR_PX,
            });
        }
        let period = f64::from(self.period_px);
        if !period.is_finite() || period <= 0.0 {
            return Err(invalid("dash pattern period"));
        }
        // Each run restarts at phase zero. The old bound divided the total
        // line length by the period, so many short runs could each restart
        // into a fresh set of on intervals while the total-length estimate
        // stayed small. Bound phase crossings by the smallest positive
        // interval instead: every loop iteration consumes at least that much
        // path (except the final iteration of a segment). Adding run_count
        // covers one partial interval per restart.
        let min_interval_px = self.intervals_px
            [..usize::try_from(self.interval_count).map_err(|_| invalid("dash interval count"))?]
            .iter()
            .copied()
            .filter(|value| *value > 0.0)
            .fold(f32::INFINITY, f32::min);
        if !min_interval_px.is_finite() || min_interval_px <= 0.0 {
            return Err(invalid("dash pattern period"));
        }
        let phase_pieces_f64 =
            (screen_length / f64::from(min_interval_px)).ceil() + run_count as f64 + 1.0;
        // Segment boundaries can split each phase piece into more body quads,
        // but they do not create caps: caps exist only at phase boundaries and
        // run endpoints. Keeping those counts separate avoids reserving two
        // round caps for every point.
        let body_pieces_f64 = phase_pieces_f64 + point_count as f64;
        if !body_pieces_f64.is_finite() || body_pieces_f64 > u64::MAX as f64 {
            return Err(LineError::LimitExceeded {
                resource: "dash pieces",
                required: u64::MAX,
                limit: self.vertex_limit,
            });
        }
        let body_pieces = body_pieces_f64 as u64;
        let phase_pieces = phase_pieces_f64 as u64;
        let cap_cost = match self.cap {
            LineCap::Butt => 0_u64,
            LineCap::Square => 6,
            LineCap::Round => cap_vertex_stride(self.arc_segments),
        };
        let join_cost = match self.join {
            LineJoin::Miter | LineJoin::Bevel => 6,
            LineJoin::Round => join_vertex_stride(self.arc_segments),
        };
        let body = body_pieces.checked_mul(6).ok_or(LineError::LimitExceeded {
            resource: "dash body vertices",
            required: u64::MAX,
            limit: self.vertex_limit,
        })?;
        let cap_pieces = phase_pieces
            .checked_add(run_count as u64)
            .and_then(|value| value.checked_mul(2))
            .ok_or(LineError::LimitExceeded {
                resource: "dash cap vertices",
                required: u64::MAX,
                limit: self.vertex_limit,
            })?;
        let caps = cap_pieces
            .checked_mul(cap_cost)
            .ok_or(LineError::LimitExceeded {
                resource: "dash cap vertices",
                required: u64::MAX,
                limit: self.vertex_limit,
            })?;
        let joins =
            (point_count as u64)
                .checked_mul(join_cost)
                .ok_or(LineError::LimitExceeded {
                    resource: "dash join vertices",
                    required: u64::MAX,
                    limit: self.vertex_limit,
                })?;
        let bound = body
            .checked_add(caps)
            .and_then(|value| value.checked_add(joins))
            .ok_or(LineError::LimitExceeded {
                resource: "dash vertices",
                required: u64::MAX,
                limit: self.vertex_limit,
            })?;
        if bound > self.vertex_limit {
            return Err(LineError::LimitExceeded {
                resource: "dash vertices",
                required: bound,
                limit: self.vertex_limit,
            });
        }
        Ok(bound.max(6))
    }
}

/// Find the interval containing `phase` in `[0, period)`.
///
/// The upper bound is exclusive, so an exact boundary selects the following
/// interval. Zero-length intervals are skipped naturally by this rule. This is
/// the CPU reference used by tests; the shader implements the same rule with
/// the uploaded prefix table.
pub(crate) fn interval_at_phase(phase: f32, prefix: &[f32], period: f32) -> u32 {
    if prefix.len() < 2 || !phase.is_finite() || !period.is_finite() || period <= 0.0 {
        return 0;
    }
    let mut value = phase % period;
    if value < 0.0 {
        value += period;
    }
    for index in 0..prefix.len() - 1 {
        if value < prefix[index + 1] {
            return index as u32;
        }
    }
    (prefix.len() - 2) as u32
}

/// Whether a phase is inside an on interval.
#[cfg(test)]
pub(crate) fn phase_is_on(phase: f32, prefix: &[f32], period: f32) -> bool {
    interval_at_phase(phase, prefix, period).is_multiple_of(2)
}

/// Cache key for the GPU phase scan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PhaseKey {
    pub(crate) data_revision: Revision,
    pub(crate) scale_bits: [u64; 2],
    pub(crate) period_bits: u32,
}

/// Cache key for generated dash geometry.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct GeometryKey {
    pub(crate) phase: PhaseKey,
    pub(crate) intervals_px: [f32; MAX_DASH_INTERVALS],
    pub(crate) interval_count: u32,
    pub(crate) offset_phase_px: f32,
    pub(crate) half_width_bits: u32,
    pub(crate) arc_segments: u32,
    pub(crate) cap: LineCap,
    pub(crate) join: LineJoin,
    pub(crate) miter_limit_bits: u32,
}

impl GeometryKey {
    pub(crate) fn new(
        phase: PhaseKey,
        scaled: ScaledDash,
        half_width_px: f32,
        width_points: f64,
        dpi: f64,
    ) -> Self {
        // Width and DPI are included through the resolved half width and the
        // already-scaled intervals. Width also appears in the uniform; a change
        // that leaves every resolved dash value identical needs no tessellation.
        let _ = (width_points, dpi);
        Self {
            phase,
            intervals_px: scaled.intervals_px,
            interval_count: scaled.interval_count,
            offset_phase_px: scaled.offset_phase_px,
            half_width_bits: half_width_px.to_bits(),
            arc_segments: scaled.arc_segments,
            cap: scaled.cap,
            join: scaled.join,
            miter_limit_bits: scaled.miter_limit.to_bits(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        GeometryKey, LineDash, MAX_DASH_INTERVALS, PhaseKey, ScaledDash, interval_at_phase,
        phase_is_on,
    };
    use crate::model::Revision;
    use crate::render::primitives::stroke::{LineCap, LineJoin};

    #[test]
    fn device_dash_capacity_bypasses_legacy_caps_but_keeps_phase_budget()
    -> Result<(), Box<dyn std::error::Error>> {
        let request = LineDash::new(&[1., 1.], 0., LineCap::Butt, LineJoin::Miter, 4.)?;
        assert!(!request.device_bounded);
        assert!(request.with_device_limits().device_bounded);
        let mut scaled = request.scale(1., 72., 0.5)?;
        assert!(scaled.vertex_bound(1_000_000, 1, 0., [1., 1.]).is_err());
        assert!(scaled.vertex_bound(2, 1, 2_000_000., [1., 1.]).is_err());
        scaled.vertex_limit = 20_000_000;
        scaled.screen_limit = f64::MAX;
        assert!(scaled.vertex_bound(1_000_000, 1, 0., [1., 1.])? > super::MAX_DASH_VERTICES);
        assert!(matches!(
            scaled.vertex_bound(2, 1, 2_000_000., [1., 1.]),
            Err(super::LineError::PrecisionBudgetExceeded { .. })
        ));
        scaled.vertex_limit = 100;
        assert!(scaled.vertex_bound(1000, 1, 0., [1., 1.]).is_err());
        let mut imprecise =
            LineDash::new(&[10_000., 10_000.], 0., LineCap::Butt, LineJoin::Miter, 4.)?
                .scale(1., 72., 0.5)?;
        imprecise.vertex_limit = u64::from(u32::MAX);
        imprecise.screen_limit = f64::MAX;
        assert!(imprecise.vertex_bound(1_000_000, 1, 0., [1., 1.]).is_err());
        Ok(())
    }

    fn dash(pattern: &[f64], offset: f64) -> Result<LineDash, Box<dyn std::error::Error>> {
        Ok(LineDash::new(
            pattern,
            offset,
            LineCap::Butt,
            LineJoin::Miter,
            4.0,
        )?)
    }

    #[test]
    fn odd_pattern_is_repeated_once() -> Result<(), Box<dyn std::error::Error>> {
        let dash = dash(&[5.0, 3.0, 1.0], 0.0)?;
        assert_eq!(dash.interval_count(), 6);
        assert_eq!(dash.intervals_points(), &[5.0, 3.0, 1.0, 5.0, 3.0, 1.0]);
        Ok(())
    }

    #[test]
    fn rejects_invalid_patterns_and_limits() {
        for pattern in [
            Vec::<f64>::new(),
            vec![0.0, 0.0],
            vec![-1.0, 2.0],
            vec![f64::NAN, 2.0],
            vec![f64::INFINITY, 2.0],
            vec![1.0; MAX_DASH_INTERVALS + 1],
            vec![1.0; 9],
        ] {
            assert!(
                dash(&pattern, 0.0).is_err(),
                "pattern should fail: {pattern:?}"
            );
        }
        assert!(LineDash::new(&[1.0, 1.0], f64::NAN, LineCap::Butt, LineJoin::Miter, 4.0).is_err());
        assert!(LineDash::new(&[1.0, 1.0], 0.0, LineCap::Butt, LineJoin::Miter, 0.5).is_err());
    }

    #[test]
    fn scale_matches_matplotlib_points_and_linewidth() -> Result<(), Box<dyn std::error::Error>> {
        let dash = dash(&[6.0, 3.0], 0.0)?;
        let scaled = dash.scale(2.0, 100.0, 3.0)?;
        // 6 * lw2 * 100/72 = 16.6667 px; 3 * lw2 * 100/72 = 8.3333 px.
        assert!((scaled.intervals_px[0] - 16.6667).abs() < 0.001);
        assert!((scaled.intervals_px[1] - 8.3333).abs() < 0.001);
        assert!((scaled.period_px - 25.0).abs() < 0.001);
        Ok(())
    }

    #[test]
    fn negative_and_periodic_offsets_use_matplotlib_positive_modulo()
    -> Result<(), Box<dyn std::error::Error>> {
        let negative = dash(&[6.0, 3.0], -2.0)?.scale(1.0, 100.0, 3.0)?;
        // Matplotlib normalizes -2 modulo the 9 pt period to 7 pt.
        let positive_equivalent = dash(&[6.0, 3.0], 7.0)?.scale(1.0, 100.0, 3.0)?;
        let positive_two = dash(&[6.0, 3.0], 2.0)?.scale(1.0, 100.0, 3.0)?;
        assert!((negative.offset_phase_px - positive_equivalent.offset_phase_px).abs() < 1e-5);
        assert!((negative.offset_phase_px - positive_two.offset_phase_px).abs() > 1.0);
        let negative_long = dash(&[6.0, 3.0], -13.0)?.scale(1.0, 100.0, 3.0)?;
        let positive_five = dash(&[6.0, 3.0], 5.0)?.scale(1.0, 100.0, 3.0)?;
        assert!((negative_long.offset_phase_px - positive_five.offset_phase_px).abs() < 1e-5);
        let period_boundary = dash(&[6.0, 3.0], 9.0)?.scale(1.0, 100.0, 3.0)?;
        assert!(period_boundary.offset_phase_px.abs() < 1e-5);
        let odd_zero = dash(&[5.0, 3.0, 1.0], 9.0)?.scale(1.0, 100.0, 3.0)?;
        assert!(
            odd_zero.offset_phase_px.abs() < 1e-5,
            "odd offset=9 must normalize against the original 9 pt period; got {}",
            odd_zero.offset_phase_px
        );
        let odd_one = dash(&[5.0, 3.0, 1.0], 10.0)?.scale(1.0, 100.0, 3.0)?;
        let odd_one_expected = 1.0 * 100.0 / 72.0;
        assert!((odd_one.offset_phase_px - odd_one_expected).abs() < 1e-4);
        Ok(())
    }

    #[test]
    fn interval_boundary_selects_following_interval() {
        let prefix = [0.0, 5.0, 8.0, 9.0, 14.0];
        let period = 14.0;
        assert_eq!(interval_at_phase(0.0, &prefix, period), 0);
        assert_eq!(interval_at_phase(5.0, &prefix, period), 1);
        assert_eq!(interval_at_phase(7.9, &prefix, period), 1);
        assert_eq!(interval_at_phase(8.0, &prefix, period), 2);
        assert!(phase_is_on(0.0, &prefix, period));
        assert!(!phase_is_on(5.0, &prefix, period));
        assert!(phase_is_on(8.0, &prefix, period));
        // Exactly one period wraps to phase zero, which is on.
        assert!(phase_is_on(14.0, &prefix, period));
    }

    #[test]
    fn phase_scan_key_is_independent_of_offset_and_cap() -> Result<(), Box<dyn std::error::Error>> {
        let base = dash(&[6.0, 3.0], 0.0)?.scale(1.0, 100.0, 3.0)?;
        let moved = dash(&[6.0, 3.0], 2.0)?.scale(1.0, 100.0, 3.0)?;
        let phase = PhaseKey {
            data_revision: Revision::default(),
            scale_bits: [64.0_f64.to_bits(), 48.0_f64.to_bits()],
            period_bits: base.period_px.to_bits(),
        };
        assert_eq!(
            GeometryKey::new(phase, base, 3.0, 1.0, 100.0).phase,
            GeometryKey::new(phase, moved, 3.0, 1.0, 100.0).phase
        );
        assert_ne!(
            GeometryKey::new(phase, base, 3.0, 1.0, 100.0),
            GeometryKey::new(phase, moved, 3.0, 1.0, 100.0)
        );
        Ok(())
    }

    #[test]
    fn vertex_bound_scales_with_pattern_and_rejects_huge_inputs()
    -> Result<(), Box<dyn std::error::Error>> {
        let scaled: ScaledDash = dash(&[6.0, 3.0], 0.0)?.scale(1.0, 100.0, 3.0)?;
        let small = scaled.vertex_bound(100, 1, 100.0, [64.0, 48.0])?;
        let dense = scaled.vertex_bound(16_384, 1, 10_000.0, [64.0, 48.0])?;
        assert!(small >= 6);
        assert!(dense > small);
        let odd = dash(&[5.0, 3.0, 1.0], 0.0)?.scale(1.0, 100.0, 3.0)?;
        // 512 px at a 25 px period contains 20 full periods, each with three
        // on intervals. The old bound counted one on interval per period and
        // silently truncated this case at the capacity guard.
        let odd_bound = odd.vertex_bound(2, 1, 512.0, [1.0, 1.0])?;
        assert!(odd_bound >= 3 * 20 * 6, "bound={odd_bound}");
        // Fifteen 1 px intervals plus one 1000 px off interval, split into
        // 100 separate 15 px runs. Each run restarts phase zero and emits
        // about eight on pieces, so the total-length estimate was too small.
        let short_runs = dash(
            &[
                1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1000.0,
            ],
            0.0,
        )?
        .scale(1.0, 72.0, 3.0)?;
        let short_run_bound = short_runs.vertex_bound(200, 100, 1500.0, [1.0, 1.0])?;
        assert!(
            short_run_bound >= 4_800,
            "short-run bound={short_run_bound}, actual body needs 4800"
        );
        let round = LineDash::new(&[6.0, 3.0], 0.0, LineCap::Round, LineJoin::Round, 4.0)?
            .scale(2.0, 100.0, 3.0)?;
        let dense_bound = round.vertex_bound(16_384, 1, 2_000.0, [1.0, 1.0])?;
        assert!(dense_bound < 600_000, "bound={dense_bound}");
        let tiny = dash(&[0.001, 0.001], 0.0)?.scale(1.0, 100.0, 3.0)?;
        assert!(
            tiny.vertex_bound(16_384, 1, 1_000_000.0, [64.0, 48.0])
                .is_err()
        );
        Ok(())
    }
}
