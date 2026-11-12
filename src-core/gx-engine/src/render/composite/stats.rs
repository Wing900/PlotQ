//! Cost accounting for the C04 route.
//!
//! Every figure here is an upper bound taken from the target size and the clip
//! scissor. The point is to make the price of per-artist intermediate targets
//! explicit, not to claim the route is free: each artist adds one coverage pass,
//! one resolve and one full-target colour read-modify-write over its clip.

use super::coverage::{CoveragePassCounters, CoverageTargetSpec};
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
    pub coverage: CoveragePassCounters,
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
        self.uniform_bytes += 32;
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
    pub fn bytes_per_layer(self, spec: CoverageTargetSpec) -> u64 {
        let coverage = spec.msaa_bytes() + spec.resolve_bytes();
        let color = spec.texels() * 8;
        coverage.saturating_add(color).saturating_add(32)
    }
}

#[cfg(test)]
mod tests {
    use super::super::coverage::{CoverageFormat, CoverageTargetSpec};
    use super::super::layer::GeometryKind;
    use super::CompositeStats;

    fn target() -> CoverageTargetSpec {
        match CoverageTargetSpec::new(640, 480, 4, CoverageFormat::R8Unorm) {
            Ok(spec) => spec,
            Err(error) => panic!("{error}"),
        }
    }

    #[test]
    fn one_drawn_layer_costs_two_passes_and_one_resolve() {
        let spec = target();
        let mut stats = CompositeStats {
            layers_total: 1,
            ..CompositeStats::default()
        };
        stats.record_drawn(spec, GeometryKind::Line, 2, spec.texels());
        assert_eq!(stats.composite_passes, 1);
        assert_eq!(stats.composite_draws, 1);
        assert_eq!(stats.coverage.passes, 1);
        assert_eq!(stats.coverage.draws, 2);
        assert_eq!(stats.coverage.resolves, 1);
        assert_eq!(stats.color_read_bytes, spec.texels() * 4);
    }

    #[test]
    fn skipped_layers_add_no_bytes() {
        let mut stats = CompositeStats {
            layers_total: 2,
            ..CompositeStats::default()
        };
        stats.record_drawn(target(), GeometryKind::Dash, 1, 1024);
        let after_first = stats.total_bytes();
        stats.record_skipped();
        assert_eq!(stats.total_bytes(), after_first);
        assert_eq!(stats.layers_skipped, 1);
        assert_eq!(stats.dash_drawn, 1);
    }

    #[test]
    fn per_layer_bytes_match_the_documented_budget() {
        let spec = target();
        let stats = CompositeStats::default();
        assert_eq!(stats.bytes_per_layer(spec), 1_536_000 + 2_457_600 + 32);
    }
}
