//! Identity and open/flushed state of one frame's upload transaction.
//!
//! Device-free so the token rules can be tested without a GPU.
//! [`super::FrameUploads`] consults this state before every change that touches
//! the arena or the staging pool.

/// Identity of one frame's upload transaction.
///
/// The value is the prepared plan's generation id. It is stored when the
/// transaction opens and compared by name afterwards; no operation reads the
/// renderer's current generation to decide whether a confirmation belongs to
/// the open transaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FrameToken(u64);

impl FrameToken {
    pub(crate) const fn new(frame_id: u64) -> Self {
        Self(frame_id)
    }

    /// Raw generation id, for test diagnostics.
    #[cfg(test)]
    pub(crate) const fn raw(self) -> u64 {
        self.0
    }
}

/// Open/flushed state of the current transaction.
#[derive(Debug, Default)]
pub(super) struct Transaction {
    token: Option<FrameToken>,
    open: bool,
    flushed: bool,
}

impl Transaction {
    pub(super) fn begin(&mut self, token: FrameToken) {
        self.token = Some(token);
        self.open = true;
        self.flushed = false;
    }

    pub(super) fn accepts(&self, token: FrameToken) -> bool {
        self.token == Some(token)
    }

    #[cfg(test)]
    pub(super) fn token(&self) -> Option<FrameToken> {
        self.token
    }

    pub(super) fn accepts_open(&self, token: FrameToken) -> bool {
        self.accepts(token) && self.open
    }

    /// Mark the open transaction as handed to a caller encoder. Repeated calls
    /// for the same token report failure so no second copy is encoded.
    pub(super) fn mark_flushed(&mut self, token: FrameToken) -> bool {
        if !self.accepts_open(token) {
            return false;
        }
        self.open = false;
        self.flushed = true;
        true
    }

    /// Close the transaction if the token owns it.
    ///
    /// A mismatched token leaves every field unchanged, including an open
    /// transaction belonging to another frame and its buffered uploads.
    pub(super) fn close(&mut self, token: FrameToken) -> bool {
        if !self.accepts(token) {
            return false;
        }
        self.token = None;
        self.open = false;
        self.flushed = false;
        true
    }
}

/// Report whether the transaction is accepting uploads.
impl Transaction {
    pub(super) fn is_open(&self) -> bool {
        self.open
    }
}

#[cfg(test)]
mod tests;
