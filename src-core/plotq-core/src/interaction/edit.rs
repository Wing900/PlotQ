/// Immutable owner data. `id` is stable data identity, never a render slot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Snapshot {
    /// Owner-assigned ID, never reused during the owning session.
    pub id: u64,
    /// Owner-assigned monotonic data revision.
    pub revision: u64,
    /// Finite coordinates in owner data space.
    pub xyz: [f64; 3],
}
/// Suggested edit relative to the exact owner snapshot captured on press.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Proposal {
    /// Monotonic token scoped to this editor instance.
    pub request: u64,
    /// Exact source snapshot captured on press.
    pub base: Snapshot,
    /// Finite suggested coordinate, not confirmed data.
    pub xyz: [f64; 3],
}
/// Owner acknowledgment; accepting can include corrected coordinates.
#[derive(Clone, Copy, Debug)]
pub enum Reply {
    /// Confirm with a newer authoritative snapshot, possibly corrected.
    Accept(Snapshot),
    /// Keep the existing owner data.
    Reject,
}
/// Only `Accepted` may replace the host's confirmed snapshot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Resolution {
    /// Host may install this authoritative owner snapshot.
    Accepted(Snapshot),
    /// Matching owner rejected the edit.
    Rejected,
    /// Current source no longer matches the captured base.
    Stale,
    /// Target is absent or replaced by another ID.
    Deleted,
    /// Reply does not match the pending request; preserve current state.
    Ignored,
    /// Matched reply has an invalid identity, revision or coordinate.
    Invalid,
}
/// Input/capture phase; pending edits retain their preview.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// No capture or pending confirmation.
    Idle,
    /// Pointer capture may update the preview.
    Dragging,
    /// Proposal emitted; wait for confirmation or cancellation.
    Pending,
}
/// One edit in flight. Dropping this value ends its reply-routing lifetime.
#[derive(Default)]
pub struct Editor {
    preview: Option<Proposal>,
    pending: bool,
    last_request: u64,
}
impl Editor {
    /// Current input/capture phase.
    pub fn phase(&self) -> Phase {
        if self.preview.is_none() {
            Phase::Idle
        } else if self.pending {
            Phase::Pending
        } else {
            Phase::Dragging
        }
    }
    /// Fails if busy, nonfinite, or no newer revision/request ID can exist.
    pub fn begin(&mut self, base: Snapshot) -> bool {
        if self.preview.is_some() || base.revision == u64::MAX || !finite(base.xyz) {
            return false;
        }
        let Some(request) = self.last_request.checked_add(1) else {
            return false;
        };
        self.last_request = request;
        self.preview = Some(Proposal {
            request,
            base,
            xyz: base.xyz,
        });
        self.pending = false;
        true
    }
    /// Update only the sparse preview, in the owner's data coordinates.
    pub fn motion(&mut self, xyz: [f64; 3]) -> bool {
        if self.pending || !finite(xyz) {
            return false;
        }
        let Some(p) = &mut self.preview else {
            return false;
        };
        p.xyz = xyz;
        true
    }
    /// Sparse preview, including stable identity and request correlation.
    pub fn preview(&self) -> Option<Proposal> {
        self.preview
    }
    /// Emit exactly one proposal and retain its preview while waiting.
    pub fn release(&mut self) -> Option<Proposal> {
        if self.pending {
            return None;
        }
        let p = self.preview?;
        self.pending = true;
        Some(p)
    }
    /// Late replies to this edit will be ignored, even after starting another.
    pub fn cancel(&mut self) {
        self.preview = None;
        self.pending = false;
    }
    /// Conservatively invalidate on deletion, identity, revision or data change.
    /// Returns whether an active edit was cancelled.
    pub fn invalidate(&mut self, current: Option<Snapshot>) -> bool {
        if self.preview.is_some_and(|p| Some(p.base) != current) {
            self.cancel();
            true
        } else {
            false
        }
    }
    /// Validate an owner reply against the current source snapshot.
    /// The owner allocates revisions; this method never invents or mutates them.
    /// An unrelated request leaves the active preview intact. A matching final
    /// reply ends it, including malformed/rejected replies.
    pub fn resolve(&mut self, request: u64, current: Option<Snapshot>, reply: Reply) -> Resolution {
        let Some(p) = self
            .preview
            .filter(|p| self.pending && p.request == request)
        else {
            return Resolution::Ignored;
        };
        self.cancel();
        let Some(current) = current.filter(|s| s.id == p.base.id) else {
            return Resolution::Deleted;
        };
        if current != p.base {
            return Resolution::Stale;
        }
        match reply {
            Reply::Reject => Resolution::Rejected,
            Reply::Accept(s)
                if s.id == p.base.id && s.revision > p.base.revision && finite(s.xyz) =>
            {
                Resolution::Accepted(s)
            }
            Reply::Accept(_) => Resolution::Invalid,
        }
    }
}
fn finite(xyz: [f64; 3]) -> bool {
    xyz.iter().all(|v| v.is_finite())
}

#[cfg(test)]
#[test]
fn exhausted_request_ids_are_not_reused() {
    let mut e = Editor {
        last_request: u64::MAX,
        ..Editor::default()
    };
    assert!(!e.begin(Snapshot {
        id: 1,
        revision: 0,
        xyz: [0.; 3]
    }));
    assert_eq!(e.phase(), Phase::Idle);
}
