/// Small hit-candidate set in front-to-back selection order.
///
/// Input IDs must already be hit-filtered and ordered exactly like drawing
/// (back-to-front). This is a policy layer, not a projection/spatial index.
/// Hosts discard this set on pointer, camera, viewport or data changes.
/// Linear de-duplication is intended for small overlap sets, not full datasets.
#[derive(Default, Debug)]
pub struct Candidates {
    ids: Vec<u64>,
    cursor: usize,
}
impl Candidates {
    /// Reverse actual draw order and remove duplicate identities.
    pub fn new(back_to_front: &[u64]) -> Self {
        let mut ids = Vec::new();
        for &id in back_to_front.iter().rev() {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        Self { ids, cursor: 0 }
    }
    /// Selected stable data identity, or none for an empty set.
    pub fn selected(&self) -> Option<u64> {
        self.ids.get(self.cursor).copied()
    }
    /// Advance toward the next underlying candidate, wrapping safely.
    pub fn cycle(&mut self) -> Option<u64> {
        if self.ids.is_empty() {
            return None;
        }
        self.cursor = (self.cursor + 1) % self.ids.len();
        self.selected()
    }
}
