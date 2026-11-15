//! Device-free descriptor residency used by both the renderer and its tests.

use crate::render::core::memory::upload::FrameToken;

/// One buffer's submitted and pending descriptor identities.
#[derive(Debug, Default)]
pub(super) struct DescriptorLedger<T> {
    pub(super) resident: Vec<T>,
    pub(super) pending_token: Option<FrameToken>,
    pub(super) pending: Vec<T>,
}

impl<T: Clone + PartialEq> DescriptorLedger<T> {
    /// Match only data known to be submitted with no newer staged write.
    pub(super) fn is_resident(&self, descriptors: &[T]) -> bool {
        self.pending_token.is_none() && self.resident.as_slice() == descriptors
    }

    /// A replacement allocation contains no previously submitted data.
    pub(super) fn invalidate(&mut self) {
        self.resident.clear();
    }

    /// Stage new contents under the frame that owns the upload transaction.
    pub(super) fn stage(&mut self, token: FrameToken, descriptors: &[T]) {
        // FrameUploads may reissue abandoned writes on the queue. The previous
        // contents are no longer safe to reuse after staging different bytes,
        // even when this frame is later aborted without its encoder submitted.
        self.invalidate();
        self.pending.clear();
        self.pending.extend_from_slice(descriptors);
        self.pending_token = Some(token);
    }

    /// Confirm only the frame that owns the staged list.
    pub(super) fn commit(&mut self, token: FrameToken) {
        if self.pending_token == Some(token) {
            self.resident.clear();
            self.resident.extend_from_slice(&self.pending);
            self.pending.clear();
            self.pending_token = None;
        }
    }

    /// Discard only this frame's pending identity; never resurrect older data.
    pub(super) fn abort(&mut self, token: FrameToken) {
        if self.pending_token == Some(token) {
            self.pending.clear();
            self.pending_token = None;
        }
    }
}
