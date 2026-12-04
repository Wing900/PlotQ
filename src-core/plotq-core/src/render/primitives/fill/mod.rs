//! Resident simple-polygon and band fills. One shared mesh arena and binding
//! serve the whole scene. This primitive never submits, clears or reads pixels.
mod error;
mod mesh;
mod path;
mod pipeline;
mod resources;
mod scene;
mod simple_ring;

pub use error::FillError;
pub use mesh::FillMesh;
pub use path::{FlattenedPath, OwnedPath, PathRing};
pub(crate) use resources::FillFrameInput;
pub(crate) use resources::FillRenderer;
pub use scene::{FillHandle, FillScene, FillStyle};

/// Observed work for one product fill frame, excluding stroke work.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FillStats {
    /// Geometry bytes staged through the shared upload collector.
    pub geometry_bytes: u64,
    /// Parameter bytes staged through the shared upload collector.
    pub parameter_bytes: u64,
    /// Number of recorded buffer-copy spans.
    pub upload_spans: u64,
    /// Device buffer objects created this frame.
    pub buffer_creations: u32,
    /// Shared bind groups created this frame.
    pub bind_group_creations: u32,
    /// Encoded draw calls, after batching and clipping.
    pub draws: u64,
    /// Fill objects in painter order.
    pub fills: u64,
}
