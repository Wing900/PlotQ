//! CPU-side accounting at explicit 3D data upload/resource creation sites.

/// Cumulative data-line or scatter work, including retired resources.
///
/// Bytes are API payloads (create_buffer_init or queue.write_buffer), not bus
/// traffic or driver allocation. Counts exclude pipelines, targets, axes/grid,
/// mesh/text and internal staging. These are not GPU allocation telemetry.
/// Construction totals cover installed resident objects, including their later
/// retirement; temporary allocations from failed whole-object installs are not
/// instrumented. Sparse patch rejection allocates no GPU resources and is counted
/// exactly as zero. Counter snapshots must not be compared across renderers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Transfer3dStats {
    /// Source record upload bytes, including initial installation.
    pub source_bytes: u64,
    /// Source upload calls, including create_buffer_init.
    pub source_writes: u64,
    /// Sorted index upload bytes.
    pub index_bytes: u64,
    /// Sorted index queue write calls.
    pub index_writes: u64,
    /// Camera and fixed-style uniform upload bytes.
    pub uniform_bytes: u64,
    /// Uniform upload calls, including initialized style buffers.
    pub uniform_writes: u64,
    /// Explicit source/scratch/uniform buffer creations.
    pub buffer_creations: u64,
    /// Explicit source/draw bind-group creations.
    pub bind_group_creations: u64,
    /// Successful CPU full depth-sort rebuilds (not their duration).
    pub sort_rebuilds: u64,
}
impl std::ops::Add for Transfer3dStats {
    type Output = Self;
    fn add(self, b: Self) -> Self {
        Self {
            source_bytes: self.source_bytes + b.source_bytes,
            source_writes: self.source_writes + b.source_writes,
            index_bytes: self.index_bytes + b.index_bytes,
            index_writes: self.index_writes + b.index_writes,
            uniform_bytes: self.uniform_bytes + b.uniform_bytes,
            uniform_writes: self.uniform_writes + b.uniform_writes,
            buffer_creations: self.buffer_creations + b.buffer_creations,
            bind_group_creations: self.bind_group_creations + b.bind_group_creations,
            sort_rebuilds: self.sort_rebuilds + b.sort_rebuilds,
        }
    }
}
impl Transfer3dStats {
    /// Difference from an earlier snapshot from the same renderer counter domain.
    /// Returns None if any counter decreased (wrong/reset counter domain).
    pub fn delta_since(self, b: Self) -> Option<Self> {
        Some(Self {
            source_bytes: self.source_bytes.checked_sub(b.source_bytes)?,
            source_writes: self.source_writes.checked_sub(b.source_writes)?,
            index_bytes: self.index_bytes.checked_sub(b.index_bytes)?,
            index_writes: self.index_writes.checked_sub(b.index_writes)?,
            uniform_bytes: self.uniform_bytes.checked_sub(b.uniform_bytes)?,
            uniform_writes: self.uniform_writes.checked_sub(b.uniform_writes)?,
            buffer_creations: self.buffer_creations.checked_sub(b.buffer_creations)?,
            bind_group_creations: self
                .bind_group_creations
                .checked_sub(b.bind_group_creations)?,
            sort_rebuilds: self.sort_rebuilds.checked_sub(b.sort_rebuilds)?,
        })
    }
}
