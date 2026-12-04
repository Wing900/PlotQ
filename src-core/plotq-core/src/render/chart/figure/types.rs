//! Borrowed descriptors in explicit painter order (the frontend resolves zorder).
use crate::draw::clip::ClipRect;
pub use crate::render::primitives::rect::Rect as FigureRect;
use crate::render::primitives::text::{
    TextLabelId,
    resident::{OverlayLabel, ResidentFrameReceipt},
};
use crate::render::{LineFrameStats, LineRenderRequest};

/// Primitive referenced by an ordered Figure item.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FigurePrimitive {
    /// Physical-pixel rectangle, with no user line or label identity.
    Rect(FigureRect),
    /// Index in FigureFrame::strokes; every stroke must occur exactly once.
    Stroke(u32),
    /// Index in FigureResources::paths; every path must occur exactly once.
    Path(u32),
    /// Exact slot and generation from FigureFrame::labels; may repeat.
    Text(TextLabelId),
    /// Index in the additive FigureMarkers requests; each occurs exactly once.
    #[cfg(feature = "gpu-marker")]
    Marker(u32),
    /// Index in FigureImages requests; each request and handle occurs once.
    #[cfg(feature = "gpu-image")]
    Image(u32),
    /// Index in FigureFills; independent view and mesh identity.
    #[cfg(feature = "gpu-fill")]
    Fill(u32),
    /// Native scene participant in backend CompositionResources, exactly once.
    #[cfg(feature = "experimental-depth")]
    Scene3d(u32),
}
/// One ordered draw with its independent physical-pixel scissor.
#[derive(Debug, Clone, Copy)]
pub struct FigureItem {
    /// Typed primitive reference; decorations never borrow a LineId.
    pub primitive: FigurePrimitive,
    /// None restores the full target. Intersects a label's own glyph clip.
    pub clip: Option<ClipRect>,
}
/// Immutable frame input. No user callback runs during preparation or encoding.
pub struct FigureFrame<'a> {
    /// Authoritative stroke requests, each with its independent transform.
    pub strokes: &'a [LineRenderRequest<'a>],
    /// All labels prepared for this frame, including omitted labels.
    pub labels: &'a [OverlayLabel],
    /// Painter order, not grouped by primitive kind.
    pub items: &'a [FigureItem],
}
/// CPU encoding/submission receipt, not GPU completion, readback or scanout.
#[derive(Debug, Clone)]
pub struct FigureFrameReceipt {
    /// Number of explicit attachment clears in this frame.
    pub clear_count: u64,
    /// Number of color render passes encoded by the coordinator.
    pub render_passes: u64,
    /// Queue::submit calls for the Figure, including parked recovery (one).
    pub frame_submissions: u64,
    /// Command buffers in that submit: frame plus optional recovery prefix.
    /// Native queue-write recovery fallback adds no command buffer here.
    pub command_buffers: u64,
    /// Actual rectangle draw calls, excluding empty clips/geometry/zero alpha.
    pub rect_draws: u64,
    /// Bytes initialized in a new immutable rect buffer; zero for cached payload.
    /// This is neither a queue write counter nor total CPU-copy traffic.
    pub rect_buffer_bytes: u64,
    /// Actual stroke preparation/compute/encoding counters.
    pub strokes: LineFrameStats,
    /// Resident upload publication diagnostics when labels were prepared.
    pub resident: Option<ResidentFrameReceipt>,
    /// Native collection preparation/upload/draw counters, when supplied.
    #[cfg(feature = "gpu-marker")]
    pub markers: Option<crate::render::primitives::marker::MarkerStats>,
    /// Image preparation and actual encoding counters when authority is supplied.
    #[cfg(feature = "gpu-image")]
    pub images: Option<crate::render::primitives::image::ImageStats>,
    /// Native mesh preparation and encoding counters.
    #[cfg(feature = "gpu-fill")]
    pub fills: Option<crate::render::primitives::fill::FillStats>,
    /// Per-view source, camera and sort traffic, in resource request order.
    #[cfg(feature = "experimental-depth")]
    pub scenes3d: Vec<Scene3dReceipt>,
}

#[cfg(feature = "experimental-depth")]
/// A submitted scene's source and ordering transfers (excluding text).
#[derive(Default, Debug, Clone)]
pub struct Scene3dReceipt {
    /// Source position/color/index payload bytes installed this frame.
    pub geometry_upload_bytes: u64,
    /// Dynamic scatter order bytes.
    pub index_upload_bytes: u64,
    /// Camera uniform bytes written.
    pub camera_upload_bytes: u64,
    /// Resident Artist count, including optional axes geometry.
    pub object_count: usize,
}
