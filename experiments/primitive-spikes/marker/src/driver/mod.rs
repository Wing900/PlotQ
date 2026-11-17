//! Experiment device, scene definitions, benchmark and the ordered marker
//! frame.
//!
//! The driver owns the adapter, device, queue, pipelines and target
//! attachments. Candidate modules borrow them. Nothing here is a product
//! backend: it exists so the spike can run real GPU work with the same target
//! contract the product's ordered route uses (`Rgba8Unorm` colour, MSAA4,
//! `Depth32Float`, sRGB-encoded premultiplied resolve).

pub mod agg;
pub mod bench;
pub mod compare;
pub mod device;
pub mod lock;
pub mod scenes;

pub use agg::{AggReference, render_layers};
pub use bench::{
    BenchInputs, BenchOutcome, BenchState, CHUNK_POINTS, Chunk, FrameState, Timing2, WORKLOADS,
    aggregate, bench_frame, million_view_met, run_matrix, uniform_slot, workload_timings,
};
pub use compare::{Comparison, compare_images, detect_negative_control};
pub use device::{FrameReport, MarkerDevice, demultiply, encoded_clear, target_bytes};
pub use lock::{GpuLock, LockError, utc_now};
pub use scenes::{MarkerScene, SceneKind, SceneLayout, marker_scene, shared_view};
