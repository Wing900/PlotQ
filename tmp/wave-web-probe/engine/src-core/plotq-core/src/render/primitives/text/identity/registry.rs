//! Stable text label slot ownership and generation validation.
use std::collections::HashMap;

/// Stable identity of one text label across frames.
///
/// `slot` identifies a position in the label set; `generation` distinguishes
/// different content that occupied the same slot. A stable frame reuses every
/// id unchanged; a content change bumps the generation via
/// [`TextLabelRegistry::refresh`]; a removal retires the slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TextLabelId {
    /// Position in the label set, allocated by [`TextLabelRegistry`].
    pub slot: u32,
    /// Content generation of this slot.
    pub generation: u32,
}

impl TextLabelId {
    /// Build an id from its raw parts.
    pub fn new(slot: u32, generation: u32) -> Self {
        Self { slot, generation }
    }
}

/// Failure of a [`TextLabelRegistry`] operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegistryError {
    /// The id's generation does not match the slot's current generation.
    StaleId {
        /// Slot that was addressed.
        slot: u32,
        /// Generation the caller supplied.
        expected: u32,
        /// Generation the registry currently holds.
        actual: u32,
    },
    /// The slot has never been allocated.
    UnknownSlot {
        /// Slot that was addressed.
        slot: u32,
    },
    /// The slot is already unoccupied; `retire` was called twice.
    DoubleRetire {
        /// Slot that was addressed.
        slot: u32,
    },
    /// A content refresh addressed a slot that has already been retired.
    RetiredSlot {
        /// Retired slot that was addressed.
        slot: u32,
    },
    /// The registry exhausted its slot address space.
    SlotOverflow,
    /// The generation counter would overflow `u32`.
    GenerationOverflow {
        /// Slot that exhausted its generation space.
        slot: u32,
    },
}

impl std::fmt::Display for RegistryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::StaleId {
                slot,
                expected,
                actual,
            } => write!(
                f,
                "stale id for slot {slot}: expected generation {expected}, current is {actual}"
            ),
            Self::UnknownSlot { slot } => write!(f, "slot {slot} was never allocated"),
            Self::DoubleRetire { slot } => {
                write!(f, "slot {slot} is already retired (double retire)")
            }
            Self::RetiredSlot { slot } => write!(f, "slot {slot} is retired"),
            Self::SlotOverflow => write!(f, "text label slot space is exhausted"),
            Self::GenerationOverflow { slot } => {
                write!(f, "generation overflow for slot {slot}")
            }
        }
    }
}

impl std::error::Error for RegistryError {}

/// Authoritative state of one slot in the registry.
#[derive(Debug, Clone, Copy)]
struct SlotEntry {
    generation: u32,
    occupied: bool,
}

/// Allocates and recycles [`TextLabelId`] slots with authority.
///
/// The registry tracks the generation and occupied state of every slot.
/// Allocation of a recycled slot always increments the generation, so a
/// retired id can never collide with a fresh one. `refresh` and `retire`
/// validate the caller's id against the current generation and reject stale,
/// unknown, or double-retire operations with [`RegistryError`].
#[derive(Debug, Default)]
pub struct TextLabelRegistry {
    next_slot: u32,
    entries: HashMap<u32, SlotEntry>,
    free_slots: Vec<u32>,
}

impl TextLabelRegistry {
    /// Create an empty registry.
    pub fn new() -> Self {
        Self::default()
    }

    /// Allocate a fresh id.
    ///
    /// A recycled slot gets `previous_generation + 1`; a brand-new slot starts
    /// at generation 0.
    ///
    /// # Errors
    ///
    /// Returns [`RegistryError::GenerationOverflow`] when a recycled slot's
    /// generation would overflow `u32`.
    pub fn allocate(&mut self) -> Result<TextLabelId, RegistryError> {
        if let Some(slot) = self.free_slots.pop() {
            let entry = self
                .entries
                .get_mut(&slot)
                .ok_or(RegistryError::UnknownSlot { slot })?;
            entry.generation = entry
                .generation
                .checked_add(1)
                .ok_or(RegistryError::GenerationOverflow { slot })?;
            entry.occupied = true;
            Ok(TextLabelId {
                slot,
                generation: entry.generation,
            })
        } else {
            let slot = self.next_slot;
            self.next_slot = self
                .next_slot
                .checked_add(1)
                .ok_or(RegistryError::SlotOverflow)?;
            self.entries.insert(
                slot,
                SlotEntry {
                    generation: 0,
                    occupied: true,
                },
            );
            Ok(TextLabelId {
                slot,
                generation: 0,
            })
        }
    }

    /// Bump the generation of an existing id, signalling a content change.
    ///
    /// The caller's id must match the slot's current generation; a stale id
    /// returns [`RegistryError::StaleId`].
    ///
    /// # Errors
    ///
    /// - [`RegistryError::StaleId`] when the id's generation is outdated.
    /// - [`RegistryError::UnknownSlot`] when the slot was never allocated.
    /// - [`RegistryError::GenerationOverflow`] when the generation would
    ///   overflow `u32`.
    pub fn refresh(&mut self, id: TextLabelId) -> Result<TextLabelId, RegistryError> {
        let entry = self
            .entries
            .get_mut(&id.slot)
            .ok_or(RegistryError::UnknownSlot { slot: id.slot })?;
        if entry.generation != id.generation {
            return Err(RegistryError::StaleId {
                slot: id.slot,
                expected: id.generation,
                actual: entry.generation,
            });
        }
        if !entry.occupied {
            return Err(RegistryError::RetiredSlot { slot: id.slot });
        }
        entry.generation = entry
            .generation
            .checked_add(1)
            .ok_or(RegistryError::GenerationOverflow { slot: id.slot })?;
        Ok(TextLabelId {
            slot: id.slot,
            generation: entry.generation,
        })
    }

    /// Mark a slot as unoccupied so a future allocation can recycle it.
    ///
    /// # Errors
    ///
    /// - [`RegistryError::StaleId`] when the id's generation is outdated.
    /// - [`RegistryError::UnknownSlot`] when the slot was never allocated.
    /// - [`RegistryError::DoubleRetire`] when the slot is already unoccupied.
    pub fn retire(&mut self, id: TextLabelId) -> Result<(), RegistryError> {
        let entry = self
            .entries
            .get_mut(&id.slot)
            .ok_or(RegistryError::UnknownSlot { slot: id.slot })?;
        if entry.generation != id.generation {
            return Err(RegistryError::StaleId {
                slot: id.slot,
                expected: id.generation,
                actual: entry.generation,
            });
        }
        if !entry.occupied {
            return Err(RegistryError::DoubleRetire { slot: id.slot });
        }
        entry.occupied = false;
        self.free_slots.push(id.slot);
        Ok(())
    }

    /// Number of slots currently allocated (not retired).
    pub fn active_slots(&self) -> u32 {
        u32::try_from(self.entries.values().filter(|e| e.occupied).count()).unwrap_or(u32::MAX)
    }
}
