//! Sparse explicit references; the host owns coordinates and primitive lifetimes.
use std::collections::{BTreeMap, BTreeSet};

/// Primitive namespace for a point reference.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum PointRefKind {
    /// Resident 3D line source.
    Line3d,
    /// Resident 3D scatter source.
    Scatter3d,
}

/// A host primitive identity and logical source slot, independent of GPU allocation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct PointRef {
    /// Host-assigned primitive ID within its kind.
    pub primitive: u64,
    /// Primitive namespace.
    pub kind: PointRefKind,
    /// Logical source slot. The host validates geometry bounds.
    pub slot: usize,
}

/// Rejection of an entire replacement. Budget is checked first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointRefError {
    /// The replacement repeats one reference.
    Duplicate,
    /// Another data identity already owns this slot.
    Claimed,
    /// The replacement would exceed the configured link limit.
    Budget,
}

/// Explicit links only: no entry for unshared points and no coordinate matching.
/// Hosts remove links before retiring primitives or point identities. Removing a
/// link does not permit reuse of a retired data identity.
pub struct PointRefs {
    max_links: usize,
    by_id: BTreeMap<u64, Vec<PointRef>>,
    claims: BTreeMap<PointRef, u64>,
}

impl PointRefs {
    /// Limit the total number of registered links, rather than bytes.
    pub fn new(max_links: usize) -> Self {
        Self {
            max_links,
            by_id: BTreeMap::new(),
            claims: BTreeMap::new(),
        }
    }

    /// Replace all references for an ID. A rejected replacement changes neither map.
    pub fn replace(&mut self, id: u64, refs: &[PointRef]) -> Result<(), PointRefError> {
        let other_links = self.link_count() - self.get(id).len();
        if refs.len() > self.max_links - other_links {
            return Err(PointRefError::Budget);
        }
        let mut seen = BTreeSet::new();
        for &link in refs {
            if !seen.insert(link) {
                return Err(PointRefError::Duplicate);
            }
            if self.claims.get(&link).is_some_and(|&owner| owner != id) {
                return Err(PointRefError::Claimed);
            }
        }
        self.remove(id);
        if !refs.is_empty() {
            self.by_id.insert(id, refs.to_vec());
            self.claims.extend(refs.iter().map(|&link| (link, id)));
        }
        Ok(())
    }

    /// Explicit links, in registration order.
    pub fn get(&self, id: u64) -> &[PointRef] {
        self.by_id.get(&id).map_or(&[], Vec::as_slice)
    }

    /// Release all claims for one stable ID.
    pub fn remove(&mut self, id: u64) {
        if let Some(links) = self.by_id.remove(&id) {
            for link in links {
                self.claims.remove(&link);
            }
        }
    }

    /// Release all links, e.g. before a host replaces a scene.
    pub fn clear(&mut self) {
        self.by_id.clear();
        self.claims.clear();
    }

    /// Number of installed links across all IDs.
    pub fn link_count(&self) -> usize {
        self.claims.len()
    }
}
