//! Description of one coverage pass and its work counters.

use super::{ClipRect, CoverageTargetSpec, ScissorRect};

/// Parameters for one artist's coverage pass.
///
/// The pass clears the coverage target to zero, rasterizes the artist's
/// existing stroke geometry and resolves the result. It never clears, resolves
/// or presents the scene color target.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CoveragePassDesc {
    /// Clip shared with the composite pass.
    pub clip: ClipRect,
    /// Keep the multisampled attachment after the resolve.
    ///
    /// `false` (the default) selects `StoreOp::Discard`: only the resolved
    /// texture is consumed, so storing the multisampled samples wastes
    /// bandwidth.
    pub store_msaa: bool,
}

impl CoveragePassDesc {
    /// Pass description for one clip rectangle with the recommended store mode.
    pub const fn for_clip(clip: ClipRect) -> Self {
        Self {
            clip,
            store_msaa: false,
        }
    }

    /// Scissor rectangle for a target of `width x height`, or `None` when the
    /// clip removes the whole artist.
    pub fn scissor(self, width: u32, height: u32) -> Option<ScissorRect> {
        self.clip.scissor(width, height)
    }
}

/// Work and bytes attributed to coverage passes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CoveragePassCounters {
    /// Coverage render passes encoded.
    pub passes: u32,
    /// Geometry draw calls re-issued into coverage passes.
    pub draws: u32,
    /// MSAA resolve operations.
    pub resolves: u32,
    /// Bytes written by the per-artist clear.
    pub clear_bytes: u64,
    /// Bytes written by resolved coverage samples (zero when the MSAA store is
    /// discarded).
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
        self.resolves += 1;
        self.clear_bytes += spec.msaa_bytes();
        self.resolve_write_bytes += spec.resolve_bytes();
        if store_msaa {
            self.msaa_store_bytes += spec.msaa_bytes();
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
    use super::super::{ClipRect, CoverageFormat, CoverageTargetSpec, ScissorRect};
    use super::{CoveragePassCounters, CoveragePassDesc};

    #[test]
    fn discard_store_does_not_count_msaa_store_bytes() {
        let spec = CoverageTargetSpec::new(64, 32, 4, CoverageFormat::R8Unorm)
            .unwrap_or_else(|error| panic!("{error}"));
        let mut counters = CoveragePassCounters::default();
        counters.record(spec, 3, false);
        assert_eq!(counters.msaa_store_bytes, 0);
        assert_eq!(counters.clear_bytes, 8192);
        assert_eq!(counters.resolve_write_bytes, 2048);
        assert_eq!(counters.total_bytes(), 10_240);
    }

    #[test]
    fn pass_desc_converts_clip_to_scissor() {
        let clip =
            ClipRect::from_bounds([2.0, 2.0], [6.0, 6.0]).unwrap_or_else(|error| panic!("{error}"));
        let desc = CoveragePassDesc::for_clip(clip);
        assert!(!desc.store_msaa);
        assert_eq!(
            desc.scissor(8, 8),
            Some(ScissorRect {
                x: 2,
                y: 2,
                width: 4,
                height: 4,
            })
        );
    }
}
