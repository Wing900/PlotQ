//! The candidate's descriptor model: family handles, variant descriptors, and
//! the full key behind them.
//!
//! Sizes are fixed by the task, not chosen here: a `StaticGlyphInstance` is
//! 16 bytes, a `GlyphVariantDesc` 32 bytes, a `FamilyMeta` 16 bytes. The static
//! assertions fail the build if a field drifts, because a shifted ABI is a
//! silently wrong image rather than a compile error.
//!
//! # Why the key is not `(font_id, glyph_id)`
//!
//! A bitmap depends on the face, the glyph, the exact pixel size, the weight,
//! both subpixel buckets, the raster flags and the quarter turn. Keying on face
//! and glyph alone would merge two bitmaps that differ and draw one of them
//! wrong. [`FamilyKey`] carries the product's `RasterKey` plus turn rather than
//! restating its fields, so the two cannot drift apart.

use matplotlib_gx_core::render::primitives::text::resident::ResidentGlyphKey;
use matplotlib_gx_core::text::RasterKey;

/// High half of a `family_handle`: the generation.
pub const HANDLE_GENERATION_SHIFT: u32 = 16;
/// Low half of a `family_handle`: the family slot.
pub const HANDLE_SLOT_MASK: u32 = 0xFFFF;
/// Largest slot index the handle can address.
pub const MAX_FAMILY_SLOTS: u32 = 0xFFFF;
/// Largest generation before the handle is exhausted. It never wraps: a
/// wrapped generation would let a stale handle address a newer family.
pub const MAX_GENERATION: u32 = 0xFFFF;

/// A packed `(generation, slot)` reference to one family of bitmaps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FamilyHandle(u32);

impl FamilyHandle {
    /// Pack a slot and generation.
    ///
    /// # Errors
    ///
    /// Returns the reason when the slot exceeds 16 bits or the generation has
    /// reached its ceiling. Refusing is the point: wrapping would alias.
    pub fn new(slot: u32, generation: u32) -> Result<Self, DescriptorError> {
        if slot > MAX_FAMILY_SLOTS {
            return Err(DescriptorError::SlotExhausted { slot });
        }
        if generation > MAX_GENERATION {
            return Err(DescriptorError::GenerationExhausted { generation });
        }
        Ok(Self((generation << HANDLE_GENERATION_SHIFT) | slot))
    }

    /// Raw packed value, as the shader reads it.
    pub fn raw(self) -> u32 {
        self.0
    }

    /// Low 16 bits: the family slot.
    pub fn slot(self) -> u32 {
        self.0 & HANDLE_SLOT_MASK
    }

    /// High 16 bits: the generation.
    pub fn generation(self) -> u32 {
        self.0 >> HANDLE_GENERATION_SHIFT
    }
}

/// Failure of a descriptor operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DescriptorError {
    /// The family slot space is full for this run.
    SlotExhausted { slot: u32 },
    /// The generation counter reached its limit; a new slot must be used.
    GenerationExhausted { generation: u32 },
    /// The handle names a generation that is no longer current.
    StaleGeneration { expected: u32, found: u32 },
    /// The handle names a slot that does not exist.
    MissingSlot { slot: u32 },
    /// The phase index is outside the family's phase count.
    PhaseOutOfRange { phase: u32, phases: u32 },
}

impl std::fmt::Display for DescriptorError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::SlotExhausted { slot } => write!(f, "family slot {slot} exceeds 16 bits"),
            Self::GenerationExhausted { generation } => {
                write!(f, "family generation {generation} reached its ceiling")
            }
            Self::StaleGeneration { expected, found } => {
                write!(f, "stale family generation: expected {expected}, handle has {found}")
            }
            Self::MissingSlot { slot } => write!(f, "family slot {slot} is not live"),
            Self::PhaseOutOfRange { phase, phases } => {
                write!(f, "phase {phase} outside 0..{phases}")
            }
        }
    }
}

/// Identity of one bitmap family: everything that changes the mask, with the
/// phase removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FamilyKey {
    /// Product raster identity: face, glyph, size bits, weight, both buckets,
    /// flags.
    pub raster: RasterKey,
    /// Quarter turn.
    pub turn: u8,
}

impl FamilyKey {
    /// Build from the product's resident key, so both paths agree on identity.
    pub fn from_resident(key: ResidentGlyphKey) -> Self {
        Self {
            raster: key.raster,
            turn: key.turn,
        }
    }

    /// Build from the parts a layout already carries.
    ///
    /// The buckets are part of the identity because they decide the bitmap. A key
    /// that dropped them would merge two different masks and draw one of them in
    /// the wrong place.
    #[allow(clippy::too_many_arguments)]
    pub fn from_parts(
        face: matplotlib_gx_core::text::FaceId,
        glyph_id: u16,
        font_size_px: f32,
        weight: u16,
        x_bucket: matplotlib_gx_core::text::SubpixelBucket,
        y_bucket: matplotlib_gx_core::text::SubpixelBucket,
        turn: u8,
    ) -> Self {
        Self {
            raster: RasterKey {
                face,
                glyph_id,
                font_size_bits: font_size_px.to_bits(),
                weight,
                x_bucket,
                y_bucket,
                flags: 0,
            },
            turn,
        }
    }

    /// The phase-free part of the key, as the variant table indexes it.
    ///
    /// The buckets stay in the key because the product's raster cache uses them
    /// to build the bitmap; the phase axis of the descriptor table is the
    /// subpixel offset the shader selects, which the instance supplies.
    pub fn without_phase(self) -> Self {
        self
    }
}

/// One bitmap variant as the shader reads it: 32 bytes.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GlyphVariantDesc {
    /// Atlas top-left, in pixels.
    pub atlas_xy: [u32; 2],
    /// Bitmap size, in pixels.
    pub size: [u32; 2],
    /// Bearings from the glyph origin, left and top, in pixels.
    pub bearing: [i32; 2],
    /// Generation of the atlas slot this variant samples.
    pub slot_generation: u32,
    /// `flags` bit 0: valid; bit 1: blank; bit 2: colour glyph (unsupported).
    pub flags: u32,
}

impl GlyphVariantDesc {
    /// Bit set when the descriptor may be drawn.
    pub const FLAG_VALID: u32 = 1;
    /// Bit set when the glyph has no ink.
    pub const FLAG_BLANK: u32 = 2;
    /// Bit set for a colour glyph, which this route does not support.
    pub const FLAG_COLOUR_UNSUPPORTED: u32 = 4;

    /// A descriptor that cannot be drawn, used for a missing variant.
    pub fn empty() -> Self {
        Self::default()
    }

    /// A blank glyph: valid to draw, but covers no pixels.
    pub fn blank(bearing: [i32; 2]) -> Self {
        Self {
            bearing,
            flags: Self::FLAG_VALID | Self::FLAG_BLANK,
            ..Self::default()
        }
    }

    /// Whether this variant has drawable area.
    pub fn is_drawable(&self) -> bool {
        self.flags & Self::FLAG_VALID != 0
            && self.flags & Self::FLAG_BLANK == 0
            && self.size[0] > 0
            && self.size[1] > 0
    }

    /// Whether this variant is a declared gap rather than a measurement.
    pub fn is_colour_unsupported(&self) -> bool {
        self.flags & Self::FLAG_COLOUR_UNSUPPORTED != 0
    }
}

/// One family's metadata: 16 bytes, stored apart from the variant table so a
/// generation cannot be hidden inside a float field.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FamilyMeta {
    /// Generation of this family slot.
    pub family_generation: u32,
    /// Generation of the atlas page the descriptors point into.
    pub atlas_generation: u32,
    /// Bit `p` set when phase `p` has a variant.
    pub valid_bucket_mask: u32,
    /// Reserved for alignment.
    pub reserved: u32,
}

impl FamilyMeta {
    /// Whether `phase` has a variant.
    pub fn has_phase(&self, phase: u32) -> bool {
        phase < 32 && self.valid_bucket_mask & (1 << phase) != 0
    }

    /// Mark `phase` as present.
    pub fn set_phase(&mut self, phase: u32) {
        if phase < 32 {
            self.valid_bucket_mask |= 1 << phase;
        }
    }
}

/// One glyph instance as the candidate uploads it: 16 bytes.
///
/// Positions are local to the label and in GX display pixels, `+Y` up. The
/// label's screen origin lives in the label uniform, so moving a label never
/// rewrites an instance row.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct StaticGlyphInstance {
    /// Local position of the bitmap's top-left corner.
    pub local_x: f32,
    pub local_y: f32,
    /// `generation << 16 | slot`.
    pub family_handle: u32,
    /// Label slot this row belongs to.
    pub label_slot: u32,
}

/// Byte size of one instance, asserted against the struct.
pub const INSTANCE_BYTES: usize = 16;
/// Byte size of one descriptor, asserted against the struct.
pub const DESC_BYTES: usize = 32;
/// Byte size of one family meta, asserted against the struct.
pub const META_BYTES: usize = 16;

const _: () = assert!(std::mem::size_of::<StaticGlyphInstance>() == INSTANCE_BYTES);
const _: () = assert!(std::mem::size_of::<GlyphVariantDesc>() == DESC_BYTES);
const _: () = assert!(std::mem::size_of::<FamilyMeta>() == META_BYTES);

/// How many phases a family table holds, and how a phase index maps to a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhaseMode {
    /// One bitmap per family, ignoring the subpixel offset.
    Single,
    /// Four horizontal phases: `slot * 4 + x_bucket`.
    FourX,
    /// Sixteen phases: `slot * 16 + x_bucket + 4 * y_bucket`.
    SixteenXy,
}

impl PhaseMode {
    /// Phase count.
    pub fn phases(self) -> u32 {
        match self {
            Self::Single => 1,
            Self::FourX => 4,
            Self::SixteenXy => 16,
        }
    }

    /// Record name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Single => "1-phase",
            Self::FourX => "4-phase",
            Self::SixteenXy => "16-phase",
        }
    }

    /// Row index for a family slot and a pair of buckets.
    ///
    /// # Errors
    ///
    /// When either bucket is outside the mode's phase span, or the arithmetic
    /// would overflow the table.
    pub fn row(self, slot: u32, x_bucket: u32, y_bucket: u32) -> Result<u32, DescriptorError> {
        let phase = self.phase(x_bucket, y_bucket)?;
        let rows = self.phases();
        slot.checked_mul(rows)
            .and_then(|base| base.checked_add(phase))
            .ok_or(DescriptorError::SlotExhausted { slot })
    }

    /// Phase index for a pair of buckets.
    ///
    /// A bucket the mode does not model is refused instead of being clamped to a
    /// neighbour: silently picking the adjacent bitmap is the failure the task's
    /// A5 clause asks this experiment to keep out.
    pub fn phase(self, x_bucket: u32, y_bucket: u32) -> Result<u32, DescriptorError> {
        match self {
            Self::Single => {
                // One bitmap per family can only stand for the Zero phase. Any
                // other bucket would draw the wrong bitmap under a valid flag, so
                // it is refused.
                if x_bucket != 0 || y_bucket != 0 {
                    return Err(DescriptorError::PhaseOutOfRange {
                        phase: x_bucket.max(y_bucket),
                        phases: 1,
                    });
                }
                Ok(0)
            }
            Self::FourX => {
                if x_bucket >= 4 {
                    return Err(DescriptorError::PhaseOutOfRange {
                        phase: x_bucket,
                        phases: 4,
                    });
                }
                // A four-phase table models the horizontal axis only. A non-zero
                // Y bucket cannot be represented, so it is refused rather than
                // silently folded onto the Zero row: that fold would draw the
                // wrong bitmap and call it a match.
                if y_bucket != 0 {
                    return Err(DescriptorError::PhaseOutOfRange {
                        phase: y_bucket,
                        phases: 4,
                    });
                }
                Ok(x_bucket)
            }
            Self::SixteenXy => {
                if x_bucket >= 4 {
                    return Err(DescriptorError::PhaseOutOfRange {
                        phase: x_bucket,
                        phases: 4,
                    });
                }
                if y_bucket >= 4 {
                    return Err(DescriptorError::PhaseOutOfRange {
                        phase: y_bucket,
                        phases: 4,
                    });
                }
                Ok(x_bucket + 4 * y_bucket)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_layout_sizes_are_what_the_task_fixes() {
        assert_eq!(std::mem::size_of::<StaticGlyphInstance>(), 16);
        assert_eq!(std::mem::size_of::<GlyphVariantDesc>(), 32);
        assert_eq!(std::mem::size_of::<FamilyMeta>(), 16);
    }

    #[test]
    fn a_handle_carries_both_halves() {
        let handle = FamilyHandle::new(17, 3).expect("valid");
        assert_eq!(handle.slot(), 17);
        assert_eq!(handle.generation(), 3);
        assert_eq!(handle.raw(), (3 << 16) | 17);
    }

    #[test]
    fn a_full_slot_space_is_refused_instead_of_wrapping() {
        assert!(FamilyHandle::new(MAX_FAMILY_SLOTS + 1, 0).is_err());
        assert!(FamilyHandle::new(0, MAX_GENERATION + 1).is_err());
        assert!(FamilyHandle::new(MAX_FAMILY_SLOTS, MAX_GENERATION).is_ok());
    }

    #[test]
    fn phase_addressing_matches_the_fixed_formulas() {
        assert_eq!(PhaseMode::FourX.row(2, 3, 0).unwrap(), 2 * 4 + 3);
        assert_eq!(PhaseMode::SixteenXy.row(1, 3, 2).unwrap(), 1 * 16 + 3 + 8);
        assert_eq!(PhaseMode::Single.row(5, 0, 0).unwrap(), 5);
    }

    #[test]
    fn a_missing_bucket_is_refused_not_clamped() {
        assert!(PhaseMode::FourX.phase(1, 2).is_err());
        assert!(PhaseMode::Single.phase(2, 0).is_err());
        assert!(PhaseMode::SixteenXy.phase(4, 0).is_err());
    }

    #[test]
    fn a_blank_descriptor_is_valid_but_undrawable() {
        let blank = GlyphVariantDesc::blank([1, -2]);
        assert!(blank.flags & GlyphVariantDesc::FLAG_VALID != 0);
        assert!(!blank.is_drawable());
        assert_eq!(blank.bearing, [1, -2]);
    }
}
