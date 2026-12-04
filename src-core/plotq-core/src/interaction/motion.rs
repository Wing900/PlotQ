//! One-slot physical-pixel motion mailbox. Discrete events are never queued here.

/// Lifetime accepted/merged/consumed/discarded motion counts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MotionStats {
    /// Finite coordinates accepted by push.
    pub inputs: u64,
    /// Accepted coordinates that replaced an unconsumed coordinate.
    pub coalesced: u64,
    /// Coordinates removed by take (not necessarily resulting in a changed point).
    pub consumed: u64,
    /// Coordinates removed at cancellation/state boundaries.
    pub discarded: u64,
}
/// Keep only the newest finite physical-pixel coordinate, using constant storage.
/// Hosts consume before release and discard before cancellation/new capture.
/// This does not coalesce press/release, wheel deltas or camera-orbit gestures.
#[derive(Default)]
pub struct MotionMailbox {
    latest: Option<[f64; 2]>,
    stats: MotionStats,
}
impl MotionMailbox {
    /// Replace any waiting coordinate; reject nonfinite input without side effects.
    pub fn push(&mut self, pixel: [f64; 2]) -> bool {
        if !pixel.iter().all(|v| v.is_finite()) {
            return false;
        }
        if self.latest.replace(pixel).is_some() {
            self.stats.coalesced += 1;
        }
        self.stats.inputs += 1;
        true
    }
    /// Consume the latest coordinate exactly once.
    pub fn take(&mut self) -> Option<[f64; 2]> {
        let pixel = self.latest.take()?;
        self.stats.consumed += 1;
        Some(pixel)
    }
    /// Drop a waiting coordinate at an input/state boundary.
    pub fn discard(&mut self) {
        if self.latest.take().is_some() {
            self.stats.discarded += 1;
        }
    }
    /// Cumulative diagnostics; clearing the mailbox does not reset them.
    pub fn stats(&self) -> MotionStats {
        self.stats
    }
}
