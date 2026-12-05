//! CPU authority and stable generational handles. GPU storage is collection-wide.
use super::{FillError, FillMesh};
use crate::draw::clip::ClipRect;
use std::sync::atomic::{AtomicU64, Ordering};

/// Identity of one fill; an old handle cannot address a reused slot or scene.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FillHandle {
    pub(super) owner: u64,
    pub(super) slot: u32,
    generation: u64,
}
/// Authored encoded sRGB8 colour and solved physical-pixel clipping.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FillStyle {
    /// Straight RGBA8; the fragment stage premultiplies once.
    pub color: [u8; 4],
    /// Optional display-space clip rectangle.
    pub clip: Option<ClipRect>,
}
impl Default for FillStyle {
    fn default() -> Self {
        Self {
            color: [0, 0, 0, 255],
            clip: None,
        }
    }
}
pub(super) struct Entry {
    pub mesh: FillMesh,
    pub style: FillStyle,
    pub data: u64,
}
struct Slot {
    generation: u64,
    entry: Option<Entry>,
}
/// Persistent CPU fill collection. Mesh construction happens only at explicit
/// geometry updates; preparing a frame never invokes a tessellator.
pub struct FillScene {
    pub(super) owner: u64,
    slots: Vec<Slot>,
    free: Vec<u32>,
    pub(super) revision: u64,
    pub(super) style_revision: u64,
}
impl Default for FillScene {
    fn default() -> Self {
        Self::new()
    }
}
impl FillScene {
    /// Empty collection, with a unique owner identity.
    pub fn new() -> Self {
        static IDS: AtomicU64 = AtomicU64::new(1);
        Self {
            owner: IDS.fetch_add(1, Ordering::Relaxed),
            slots: Vec::new(),
            free: Vec::new(),
            revision: 0,
            style_revision: 0,
        }
    }
    /// Insert a validated mesh. Deleted slots are reused with a new generation.
    pub fn insert(&mut self, mesh: FillMesh, style: FillStyle) -> Result<FillHandle, FillError> {
        let index = self.free.pop().map_or(self.slots.len(), |v| v as usize);
        u32::try_from(index).map_err(|_| FillError::Limit("fill slot index"))?;
        if index == self.slots.len() {
            self.slots
                .try_reserve(1)
                .map_err(|_| FillError::Limit("fill slot allocation"))?;
        }
        self.revision += 1;
        let entry = Entry {
            mesh,
            style,
            data: self.revision,
        };
        if index == self.slots.len() {
            self.slots.push(Slot {
                generation: 0,
                entry: Some(entry),
            });
        } else {
            self.slots[index].entry = Some(entry);
        }
        Ok(FillHandle {
            owner: self.owner,
            slot: index as u32,
            generation: self.slots[index].generation,
        })
    }
    /// Replace geometry after validating/triangulating a new immutable mesh.
    pub fn set_mesh(&mut self, id: FillHandle, mesh: FillMesh) -> Result<(), FillError> {
        self.get(id)?;
        self.revision += 1;
        let rev = self.revision;
        let entry = self.get_mut(id)?;
        entry.mesh = mesh;
        entry.data = rev;
        Ok(())
    }
    /// Change only appearance; geometry revisions remain unchanged.
    pub fn set_style(&mut self, id: FillHandle, style: FillStyle) -> Result<(), FillError> {
        if self.get(id)?.style != style {
            self.get_mut(id)?.style = style;
            self.style_revision += 1;
        }
        Ok(())
    }
    /// Remove one object and invalidate its handle.
    pub fn remove(&mut self, id: FillHandle) -> Result<(), FillError> {
        self.get(id)?;
        let s = &mut self.slots[id.slot as usize];
        s.entry = None;
        s.generation += 1;
        self.free.push(id.slot);
        self.revision += 1;
        Ok(())
    }
    /// Validate full identity and return the authored style.
    ///
    /// # Errors
    /// Returns StaleHandle for foreign, deleted or recycled identities.
    pub fn style(&self, id: FillHandle) -> Result<FillStyle, FillError> {
        Ok(self.get(id)?.style)
    }
    pub(super) fn get(&self, id: FillHandle) -> Result<&Entry, FillError> {
        let slot = self
            .slots
            .get(id.slot as usize)
            .ok_or(FillError::StaleHandle)?;
        if id.owner != self.owner || id.generation != slot.generation {
            return Err(FillError::StaleHandle);
        }
        slot.entry.as_ref().ok_or(FillError::StaleHandle)
    }
    pub(super) fn entries(&self) -> impl Iterator<Item = (usize, &Entry)> {
        self.slots
            .iter()
            .enumerate()
            .filter_map(|(i, s)| s.entry.as_ref().map(|e| (i, e)))
    }
    pub(super) fn slot_count(&self) -> usize {
        self.slots.len()
    }
    fn get_mut(&mut self, id: FillHandle) -> Result<&mut Entry, FillError> {
        self.get(id)?;
        self.slots[id.slot as usize]
            .entry
            .as_mut()
            .ok_or(FillError::StaleHandle)
    }
}
