//! C: Image/Heatmap spike candidate.
//!
//! Resident-texture image primitive with frozen matplotlib-compatible
//! semantics. Split by review responsibility:
//!
//! * [`request`] - input validation and typed rejects,
//! * [`colors`] - normalize/LUT quantization rules shared CPU/GPU,
//! * [`dirty_rect`] - dirty planning, merge and byte accounting,
//! * [`precision`] - f32 colour budgets,
//! * [`resources`] - resident textures and the thin upload adapter,
//! * [`pipeline`] - WGSL-facing params and pipeline creation,
//! * [`prepare`] - data-to-texture updates with counters,
//! * [`encode`] - pass borrowing and the single draw call,
//!
//! The candidate never creates a device, queue or surface and never
//! submits; the experiment driver owns those and the GPU lock discipline
//! around them.

// Re-exports below form the full candidate API for the driver and the future
// product integration; in-crate partial use triggers `unused_imports`.
#![allow(unused_imports)]

pub mod colors;
pub mod dirty_rect;
pub mod encode;
pub mod pipeline;
pub mod precision;
pub mod prepare;
pub mod request;
pub mod resources;

pub use colors::{LutSpec, NormParams};
pub use dirty_rect::{DirtyPolicy, PlannedUpload};
pub use encode::{DeviceHandles, EncodeStats, encode_image};
pub use prepare::{ImagePreparer, PrepReport};
pub use request::{
    DataPath, ImageError, ImageRequest, InterpMode, OrderedExtent, Origin, TexelRect,
};
pub use resources::{Generation, ImageResident, UploadAdapter, UploadStats};
