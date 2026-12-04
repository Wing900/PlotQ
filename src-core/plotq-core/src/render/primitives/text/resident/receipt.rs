//! What one resident-text frame published.
//!
//! The receipt is the answer to "did this frame reach the GPU?". A frame whose
//! upload was parked as recovery work is not a drawn frame: the target shows
//! whatever the previous submission left there. Callers report a frame from the
//! receipt instead of from the fact that `submit` returned.

use super::FlushOutcome;

/// Result of closing one resident-text frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ResidentFrameReceipt {
    /// Submission id registered with the completion callback, or zero when the
    /// overlay was not initialised.
    pub submission: u64,
    /// Whether this submission carries the frame's device bytes.
    ///
    /// `false` means the upload was parked as recovery work and the frame must
    /// not be reported as drawn: the target still shows stale data.
    pub published: bool,
    /// What the frame's flush did, for diagnostics and for the recovery policy.
    pub flush: FlushOutcome,
}
