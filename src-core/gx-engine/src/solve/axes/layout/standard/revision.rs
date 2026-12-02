use crate::model::figure::{Domain, InputRevisions, ViewId};

/// Standard layout identity taken from the Figure input authority.
/// Geometry/text hashes and render-accepted revisions are deliberately absent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StandardLayoutKey {
    /// Exact Figure-owned declaration identity, including generation.
    pub owner: ViewId,
    /// Range, Layout, Font, Structure and Target domain stamps.
    pub domains: [u64; 5],
}

impl StandardLayoutKey {
    /// Read the geometry dependency stamps without consuming render-dirty state.
    pub fn new(owner: ViewId, revisions: InputRevisions) -> Self {
        Self {
            owner,
            domains: [
                Domain::Range,
                Domain::Layout,
                Domain::Font,
                Domain::Structure,
                Domain::Target,
            ]
            .map(|domain| revisions.get(domain)),
        }
    }
}
