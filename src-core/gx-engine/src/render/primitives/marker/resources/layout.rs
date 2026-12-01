//! One frame's marker layout: which collection owns which range.
//!
//! The layout is computed once per frame from the frame's real point counts,
//! before any buffer is reserved or any byte is staged. Every range is
//! contiguous and non-overlapping, and every byte count uses checked
//! arithmetic so an impossible frame is a typed error rather than a wrapped
//! offset.

use super::super::descriptor::{INSTANCE_STRIDE_BYTES, UNIFORM_STRIDE_BYTES};
use super::super::error::MarkerError;

/// One collection's place in the frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CollectionSlot {
    /// Slot index inside the scene, for diagnostics and clip resolution.
    pub(crate) slot: u32,
    /// First point index inside the shared point buffer.
    pub(crate) point_base: u32,
    /// Real number of points this collection draws.
    pub(crate) point_count: u32,
    /// Index of this collection's descriptor and uniform record.
    pub(crate) index: u32,
    /// First optional per-point appearance record in the descriptor buffer.
    pub(crate) attribute_base: u32,
}

/// One frame's complete layout.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct FrameLayout {
    collections: Vec<CollectionSlot>,
    total_points: u64,
    point_bytes: u64,
    descriptor_bytes: u64,
    uniform_bytes: u64,
}

impl FrameLayout {
    /// Plan the layout for `point_counts` in painter order.
    ///
    /// # Errors
    ///
    /// [`MarkerError::LimitExceeded`] when the point index or a byte count
    /// overflows.
    pub(crate) fn plan(point_counts: &[u32]) -> Result<Self, MarkerError> {
        let mut collections = Vec::with_capacity(point_counts.len());
        let mut base = 0_u32;
        for (index, count) in point_counts.iter().copied().enumerate() {
            let index = u32::try_from(index)
                .ok()
                .filter(|index| {
                    index
                        .checked_add(1)
                        .and_then(|end| end.checked_mul(4))
                        .is_some()
                })
                .ok_or(MarkerError::LimitExceeded {
                    resource: "marker collection vertex range",
                    required: (index as u64).saturating_add(1).saturating_mul(4),
                    limit: u64::from(u32::MAX),
                })?;
            let point_base = base;
            base = base.checked_add(count).ok_or(MarkerError::LimitExceeded {
                resource: "marker points",
                required: u64::from(point_base) + u64::from(count),
                limit: u64::from(u32::MAX),
            })?;
            collections.push(CollectionSlot {
                slot: index,
                point_base,
                point_count: count,
                index,
                attribute_base: 0,
            });
        }
        let total_points = u64::from(base);
        let point_bytes = total_points
            .checked_mul(8)
            .ok_or(MarkerError::LimitExceeded {
                resource: "marker point bytes",
                required: u64::MAX,
                limit: u64::MAX,
            })?;
        let records = collections.len() as u64;
        let descriptor_bytes =
            records
                .checked_mul(INSTANCE_STRIDE_BYTES)
                .ok_or(MarkerError::LimitExceeded {
                    resource: "marker descriptor bytes",
                    required: u64::MAX,
                    limit: u64::MAX,
                })?;
        let uniform_bytes =
            records
                .checked_mul(UNIFORM_STRIDE_BYTES)
                .ok_or(MarkerError::LimitExceeded {
                    resource: "marker uniform bytes",
                    required: u64::MAX,
                    limit: u64::MAX,
                })?;
        Ok(Self {
            collections,
            total_points,
            point_bytes,
            descriptor_bytes,
            uniform_bytes,
        })
    }

    /// Add appearance records without changing any resident point ranges.
    pub(crate) fn with_attributes(mut self, styled: &[bool]) -> Result<Self, MarkerError> {
        let mut records = self.collections.len() as u64;
        for (collection, enabled) in self.collections.iter_mut().zip(styled) {
            if *enabled {
                collection.attribute_base =
                    u32::try_from(records).map_err(|_| MarkerError::LimitExceeded {
                        resource: "marker attribute indices",
                        required: records,
                        limit: u64::from(u32::MAX),
                    })?;
                records += u64::from(collection.point_count);
            }
        }
        if records > u64::from(u32::MAX) {
            return Err(MarkerError::LimitExceeded {
                resource: "marker attribute indices",
                required: records,
                limit: u64::from(u32::MAX),
            });
        }
        self.descriptor_bytes =
            records
                .checked_mul(INSTANCE_STRIDE_BYTES)
                .ok_or(MarkerError::LimitExceeded {
                    resource: "marker attribute bytes",
                    required: u64::MAX,
                    limit: u64::MAX,
                })?;
        Ok(self)
    }

    /// Reserve trailing template records independently of vector appearance and points.
    pub(crate) fn append_glyph(&mut self, bytes: usize) -> Result<u32, MarkerError> {
        let base = self.descriptor_bytes / INSTANCE_STRIDE_BYTES;
        let end = self
            .descriptor_bytes
            .checked_add(bytes as u64)
            .filter(|n| n / INSTANCE_STRIDE_BYTES <= u64::from(u32::MAX))
            .ok_or(MarkerError::LimitExceeded {
                resource: "marker glyph records",
                required: bytes as u64,
                limit: u64::from(u32::MAX) * INSTANCE_STRIDE_BYTES,
            })?;
        self.descriptor_bytes = end;
        Ok(base as u32)
    }
    /// Collections in painter order.
    pub(crate) fn collections(&self) -> &[CollectionSlot] {
        &self.collections
    }

    /// Total real points.
    pub(crate) fn total_points(&self) -> u64 {
        self.total_points
    }

    /// Bytes the point buffer must hold.
    pub(crate) fn point_bytes(&self) -> u64 {
        self.point_bytes
    }

    /// Bytes the descriptor buffer must hold.
    pub(crate) fn descriptor_bytes(&self) -> u64 {
        self.descriptor_bytes
    }

    /// Bytes the uniform buffer must hold.
    pub(crate) fn uniform_bytes(&self) -> u64 {
        self.uniform_bytes
    }

    /// Byte offset of one collection's point range.
    pub(crate) fn point_offset(&self, collection: &CollectionSlot) -> u64 {
        u64::from(collection.point_base) * 8
    }

    /// Byte offset of one collection's descriptor record.
    pub(crate) fn descriptor_offset(&self, collection: &CollectionSlot) -> u64 {
        u64::from(collection.index) * INSTANCE_STRIDE_BYTES
    }

    /// Byte offset of one collection's uniform record.
    pub(crate) fn uniform_offset(&self, collection: &CollectionSlot) -> u64 {
        u64::from(collection.index) * UNIFORM_STRIDE_BYTES
    }

    /// Reject a layout the device cannot hold.
    ///
    /// # Errors
    ///
    /// [`MarkerError::LimitExceeded`] naming the first buffer above `limit`.
    pub(crate) fn check_limits(&self, limit: u64) -> Result<(), MarkerError> {
        for (resource, required) in [
            ("marker point bytes", self.point_bytes),
            ("marker descriptor bytes", self.descriptor_bytes),
            ("marker uniform bytes", self.uniform_bytes),
        ] {
            if required > limit {
                return Err(MarkerError::LimitExceeded {
                    resource,
                    required,
                    limit,
                });
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::FrameLayout;

    #[test]
    fn a_three_point_collection_owns_its_real_range() {
        let layout = FrameLayout::plan(&[3]).expect("layout");
        assert_eq!(layout.collections().len(), 1);
        assert_eq!(layout.total_points(), 3);
        assert_eq!(layout.point_bytes(), 24);
        let collection = layout.collections()[0];
        assert_eq!(collection.point_base, 0);
        assert_eq!(collection.point_count, 3);
        assert_eq!(collection.point_count, 3);
    }

    #[test]
    fn two_collections_get_disjoint_ranges() {
        let layout = FrameLayout::plan(&[2, 3]).expect("layout");
        assert_eq!(layout.total_points(), 5);
        assert_eq!(layout.point_bytes(), 40);
        let first = layout.collections()[0];
        let second = layout.collections()[1];
        assert_eq!(first.point_base, 0);
        assert_eq!(second.point_base, 2);
        assert_eq!(second.point_count, 3);
        assert_eq!(layout.point_offset(&second), 16);
        assert_eq!(layout.descriptor_offset(&second), 64);
        assert_eq!(layout.uniform_offset(&second), 64);
    }

    #[test]
    fn an_empty_collection_occupies_no_points() {
        let layout = FrameLayout::plan(&[0, 4]).expect("layout");
        assert_eq!(layout.total_points(), 4);
        assert_eq!(layout.collections()[0].point_count, 0);
        assert_eq!(layout.collections()[1].point_base, 0);
    }

    #[test]
    fn a_point_index_overflow_is_typed() {
        assert!(FrameLayout::plan(&[u32::MAX, 1]).is_err());
    }
}
