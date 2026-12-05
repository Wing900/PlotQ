//! Opt-in scheduling controls and completion observation for surface probes.
//! All resource state remains owned by LineRenderer; display never calls wait.
use crate::render::core::clock::Duration;
use crate::render::{RenderError, SurfaceRenderer};

impl SurfaceRenderer<'_> {
    /// Select the shared-arena point merge path for subsequent frames.
    pub fn set_merge_points(&mut self, enabled: bool) {
        self.line.set_merge_points(enabled);
    }
    /// Whether the shared-arena point merge path is selected.
    pub fn merge_points(&self) -> bool {
        self.line.merge_points()
    }
    /// Skip legacy uniforms only where the ordered-depth consumer uses instances.
    pub fn set_skip_legacy_uniforms(&mut self, enabled: bool) {
        self.line.set_skip_legacy_uniforms(enabled);
    }
    /// Whether unused legacy uniform preparation may be skipped.
    pub fn skip_legacy_uniforms(&self) -> bool {
        self.line.skip_legacy_uniforms()
    }
    /// Select the fused short-line prepare path for subsequent depth frames.
    pub fn set_fuse_batch(&mut self, enabled: bool) {
        self.line.set_fuse_batch(enabled);
    }
    /// Whether fused short-line prepare is selected.
    pub fn fuse_batch(&self) -> bool {
        self.line.fuse_batch()
    }
    /// Number of resource-ID hash lookups, for stable-frame measurements.
    pub fn line_lookups(&self) -> u64 {
        self.line.line_lookups()
    }
    /// Explicitly wait for all work currently submitted on this device.
    /// This diagnostic drain is not an exact-frame benchmark endpoint. Normal
    /// display remains asynchronous and performs no CPU pixel readback.
    pub fn wait_for_submitted_work(&self, timeout: Duration) -> Result<(), RenderError> {
        crate::render::core::diagnostics::completion::wait_for_completion(
            &self.device,
            None,
            timeout,
        )
    }
}
