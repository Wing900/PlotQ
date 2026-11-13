//! Cost accounting for the C04 route.
//!
//! Every figure is arithmetic from the target size and the clip scissor. The
//! point is to make the price of per-artist intermediate targets explicit: each
//! drawn artist adds one coverage pass, one coverage clear, one resolve when
//! multisampled, and one full-target colour read-modify-write over its scissor.
//!
//! The scene target is single-sample in this contract, so there is no scene
//! resolve to count. A 1080p frame with 10 artists moves roughly 270 MB of
//! coverage and colour traffic; that figure is a budget, not a measurement.

use super::coverage::CoverageTargetSpec;
use super::gpu::COMPOSITE_UNIFORM_BYTES;
use super::layer::GeometryKind;

/// Work and bytes attributed to one frame's composite stage.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CompositeStats {
    /// Layers in the plan.
    pub layers_total: u32,
    /// Layers that encoded a coverage and a composite pass.
    pub layers_drawn: u32,
    /// Layers skipped by the zero-alpha or empty-clip rule.
    pub layers_skipped: u32,
    /// Drawn solid line layers.
    pub lines_drawn: u32,
    /// Drawn dash layers.
    pub dash_drawn: u32,
    /// Drawn curve layers.
    pub curves_drawn: u32,
    /// Coverage pass work and bytes.
    pub coverage: super::coverage::CoveragePassCounters,
    /// Composite render passes encoded.
    pub composite_passes: u32,
    /// Fullscreen composite draws encoded (one per drawn layer).
    pub composite_draws: u32,
    /// Vertices submitted by composite draws.
    pub composite_vertices: u64,
    /// Uniform bytes written for composite draws.
    pub uniform_bytes: u64,
    /// Colour target bytes read by blending.
    pub color_read_bytes: u64,
    /// Colour target bytes written by blending.
    pub color_write_bytes: u64,
}

impl CompositeStats {
    /// Record one drawn layer.
    ///
    /// `geometry_draws` is the number of draw calls the artist already issues
    /// into the colour target; the coverage pass repeats exactly those.
    /// `composite_pixels` is the scissor area, which bounds the colour
    /// read-modify-write.
    pub fn record_drawn(
        &mut self,
        spec: CoverageTargetSpec,
        geometry: GeometryKind,
        geometry_draws: u32,
        composite_pixels: u64,
    ) {
        self.layers_drawn += 1;
        match geometry {
            GeometryKind::Line => self.lines_drawn += 1,
            GeometryKind::Dash => self.dash_drawn += 1,
            GeometryKind::Curve => self.curves_drawn += 1,
        }
        self.coverage.record(spec, geometry_draws, false);
        self.composite_passes += 1;
        self.composite_draws += 1;
        self.composite_vertices += 3;
        self.uniform_bytes += COMPOSITE_UNIFORM_BYTES;
        self.color_read_bytes += composite_pixels * 4;
        self.color_write_bytes += composite_pixels * 4;
    }

    /// Record one skipped layer.
    pub fn record_skipped(&mut self) {
        self.layers_skipped += 1;
    }

    /// Bytes moved by the composite stage for the recorded frame.
    pub const fn total_bytes(self) -> u64 {
        self.coverage
            .total_bytes()
            .saturating_add(self.color_read_bytes)
            .saturating_add(self.color_write_bytes)
            .saturating_add(self.uniform_bytes)
    }

    /// Bytes attributable to one artist, the figure to quote in budgets.
    ///
    /// Coverage clear plus coverage resolve (none at one sample) plus one
    /// full-target colour read and write plus one uniform slot.
    pub fn bytes_per_layer(self, spec: CoverageTargetSpec) -> u64 {
        let resolve = if spec.is_multisampled() {
            spec.resolve_bytes()
        } else {
            0
        };
        spec.clear_bytes()
            .saturating_add(resolve)
            .saturating_add(spec.texels() * 8)
            .saturating_add(COMPOSITE_UNIFORM_BYTES)
    }
}

#[cfg(test)]
mod tests {
    use super::super::GeometryKind;
    use super::super::coverage::{CoverageFormat, CoverageTargetSpec};
    use super::super::gpu::COMPOSITE_UNIFORM_BYTES;
    use super::CompositeStats;
    fn spec(sample_count: u32) -> CoverageTargetSpec {
        match CoverageTargetSpec::new(640, 480, sample_count, CoverageFormat::R8Unorm) {
            Ok(spec) => spec,
            Err(error) => panic!("{error}"),
        }
    }

    #[test]
    fn drawn_layer_records_one_coverage_and_one_composite_pass() {
        let mut stats = CompositeStats::default();
        let spec = spec(4);
        stats.record_drawn(spec, GeometryKind::Line, 5, 1_000);
        assert_eq!(stats.layers_drawn, 1);
        assert_eq!(stats.lines_drawn, 1);
        assert_eq!(stats.coverage.passes, 1);
        assert_eq!(stats.coverage.draws, 5);
        assert_eq!(stats.coverage.resolves, 1);
        assert_eq!(stats.composite_passes, 1);
        assert_eq!(stats.color_read_bytes, 4_000);
        assert_eq!(stats.color_write_bytes, 4_000);
    }

    #[test]
    fn single_sample_layer_counts_one_clear_and_no_resolve() {
        let mut stats = CompositeStats::default();
        stats.record_drawn(spec(1), GeometryKind::Dash, 1, 10);
        assert_eq!(stats.coverage.resolves, 0);
        assert_eq!(stats.coverage.resolve_write_bytes, 0);
        assert_eq!(stats.coverage.clear_bytes, 307_200);
    }

    #[test]
    fn four_sample_bytes_per_layer_includes_both_coverage_textures() {
        let stats = CompositeStats::default();
        assert_eq!(
            stats.bytes_per_layer(spec(4)),
            1_228_800 + 307_200 + 2_457_600 + COMPOSITE_UNIFORM_BYTES
        );
    }

    #[test]
    fn single_sample_bytes_per_layer_omits_the_phantom_resolve() {
        let stats = CompositeStats::default();
        assert_eq!(
            stats.bytes_per_layer(spec(1)),
            307_200 + 2_457_600 + COMPOSITE_UNIFORM_BYTES
        );
    }
}
