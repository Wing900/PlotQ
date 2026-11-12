//! Description of one coverage pass and its work counters.
//!
//! Clip state is not resolved here. The pass consumes the outcome that
//! [`crate::draw::clip`] produced for the same ordered slot, so the coverage
//! pass, the composite pass and the opaque stroke pass cannot disagree about
//! an artist's boundary.

use crate::draw::clip::{ClipOutcome, ClipTarget, ScissorAction, ScissorRect};

use super::CoverageTargetSpec;

/// Parameters for one artist's coverage pass.
///
/// The pass clears the coverage attachment to zero, rasterizes the artist's
/// existing stroke geometry and resolves the result. It never clears, resolves
/// or presents the scene color target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CoveragePassDesc {
    /// Clip outcome of the same ordered slot.
    pub clip: ClipOutcome,
    /// Keep the multisampled attachment after the resolve.
    ///
    /// `false` (the default) selects `StoreOp::Discard`: the next artist clears
    /// the attachment again, so storing the samples wastes bandwidth. Discard
    /// is only harmless because the resolve target keeps the result.
    pub store_msaa: bool,
}

impl CoveragePassDesc {
    /// Pass description for one resolved clip outcome.
    pub const fn for_clip(clip: ClipOutcome) -> Self {
        Self {
            clip,
            store_msaa: false,
        }
    }

    /// Scissor to set for this pass, or `None` when the slot must not draw.
    ///
    /// `Unclipped` still returns the full-target rect: wgpu keeps the last
    /// scissor across draws, so the previous slot's rect cannot be inherited.
    pub fn scissor(self, target: ClipTarget) -> Option<ScissorRect> {
        match self.clip.action(target) {
            ScissorAction::Set(rect) => Some(rect),
            ScissorAction::SkipDraw => None,
        }
    }
}

/// Work and bytes attributed to coverage passes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CoveragePassCounters {
    /// Coverage render passes encoded.
    pub passes: u32,
    /// Geometry draw calls re-issued into coverage passes.
    pub draws: u32,
    /// Multisample resolve operations.
    pub resolves: u32,
    /// Bytes written by the per-artist clear.
    pub clear_bytes: u64,
    /// Bytes written by resolved coverage samples (zero when the MSAA store is
    /// discarded, and zero without MSAA).
    pub msaa_store_bytes: u64,
    /// Bytes written by the resolve.
    pub resolve_write_bytes: u64,
}

impl CoveragePassCounters {
    /// Record one coverage pass.
    ///
    /// `draws` is the number of geometry draw calls the artist already issues
    /// for its color draw; the coverage pass repeats exactly those draws into
    /// the coverage target.
    pub fn record(&mut self, spec: CoverageTargetSpec, draws: u32, store_msaa: bool) {
        self.passes += 1;
        self.draws += draws;
        self.clear_bytes += spec.clear_bytes();
        if spec.is_multisampled() {
            self.resolves += 1;
            self.resolve_write_bytes += spec.resolve_bytes();
            if store_msaa {
                self.msaa_store_bytes += spec.attachment_bytes();
            }
        }
    }

    /// Bytes the coverage stage moves for the recorded artists.
    pub const fn total_bytes(self) -> u64 {
        self.clear_bytes
            .saturating_add(self.msaa_store_bytes)
            .saturating_add(self.resolve_write_bytes)
    }
}

#[cfg(test)]
mod tests {
    use crate::draw::clip::{ClipOutcome, ClipTarget, ScissorRect};

    use super::super::{CoverageFormat, CoverageTargetSpec};
    use super::{CoveragePassCounters, CoveragePassDesc};

    fn spec(sample_count: u32) -> CoverageTargetSpec {
        match CoverageTargetSpec::new(64, 32, sample_count, CoverageFormat::R8Unorm) {
            Ok(spec) => spec,
            Err(error) => panic!("{error}"),
        }
    }

    fn target() -> ClipTarget {
        match ClipTarget::new(64, 32) {
            Ok(target) => target,
            Err(error) => panic!("{error}"),
        }
    }

    fn scissor() -> ClipOutcome {
        match ScissorRect::new(2, 2, 4, 4) {
            Ok(rect) => ClipOutcome::Scissor(rect),
            Err(error) => panic!("{error}"),
        }
    }

    #[test]
    fn discard_store_does_not_count_msaa_store_bytes() {
        let mut counters = CoveragePassCounters::default();
        counters.record(spec(4), 3, false);
        assert_eq!(counters.msaa_store_bytes, 0);
        assert_eq!(counters.resolves, 1);
        assert_eq!(counters.clear_bytes, 8192);
        assert_eq!(counters.resolve_write_bytes, 2048);
        assert_eq!(counters.total_bytes(), 10_240);
    }

    #[test]
    fn single_sample_pass_has_no_resolve_and_no_phantom_msaa_bytes() {
        let mut counters = CoveragePassCounters::default();
        counters.record(spec(1), 2, false);
        assert_eq!(counters.resolves, 0);
        assert_eq!(counters.resolve_write_bytes, 0);
        assert_eq!(counters.clear_bytes, 2048);
        assert_eq!(counters.total_bytes(), 2048);
    }

    #[test]
    fn stored_msaa_samples_are_counted() {
        let mut counters = CoveragePassCounters::default();
        counters.record(spec(4), 1, true);
        assert_eq!(counters.msaa_store_bytes, 8192);
        assert_eq!(counters.total_bytes(), 18_432);
    }

    #[test]
    fn pass_desc_consumes_the_resolved_scissor() {
        let desc = CoveragePassDesc::for_clip(scissor());
        assert!(!desc.store_msaa);
        assert_eq!(desc.scissor(target()), scissor().scissor());
    }

    #[test]
    fn empty_clip_skips_the_pass_and_unclipped_restores_the_full_rect() {
        assert_eq!(
            CoveragePassDesc::for_clip(ClipOutcome::Empty).scissor(target()),
            None
        );
        assert_eq!(
            CoveragePassDesc::for_clip(ClipOutcome::Unclipped).scissor(target()),
            Some(ScissorRect::full(target()))
        );
    }
}
