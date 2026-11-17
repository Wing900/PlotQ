//! Experiment device, scene definitions and the ordered fill frame.
//!
//! The driver owns the adapter, device, queue, pipeline and target
//! attachments. Candidate modules borrow them. Nothing here is a product
//! backend: it exists so the spike can run real GPU work with the same target
//! contract the product's ordered route uses (`Rgba8Unorm` colour, MSAA4,
//! `Depth32Float`, sRGB-encoded premultiplied resolve).

pub mod agg;
pub mod compare;
pub mod device;
pub mod lock;
pub mod scenes;

pub use agg::{AggReference, render_ordered_rings};
pub use compare::{Comparison, compare_images};
pub use device::{FillDevice, FrameReport};
pub use lock::{GpuLock, LockError, utc_now};
pub use scenes::{PolygonScene, SceneKind, band_scene, polygon_scene};
