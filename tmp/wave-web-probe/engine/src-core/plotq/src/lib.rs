//! Retained drawing directly from Rust. See `docs/plotq-app.md` in the repository.
mod canvas;
mod context;
mod fonts;
mod geometry;
mod init;
mod native3d;
mod runtime;
mod scene;
mod types;
pub use canvas::Canvas;
#[cfg(feature = "video")]
mod video;
#[cfg(feature = "video-diagnostics")]
pub use plotq_core::render::backends::composition::CompositionTiming as RenderTiming;
#[cfg(feature = "video-diagnostics")]
pub use video::{VideoCaptureProbe, VideoCaptureTiming};
#[cfg(feature = "video")]
pub use video::{VideoComplexity, VideoOptions, VideoSummary, VideoWriter};
#[cfg(test)]
mod acceptance;

pub use context::FrameCtx;
pub use init::InitCtx;
pub use plotq_core::text::{FontFaceRecord, FontManifest, FontRole};
pub use runtime::App;
pub use types::*;
pub use winit::event::MouseButton;
pub use winit::keyboard::KeyCode;
#[cfg(all(target_arch = "wasm32", feature = "web"))]
mod web;
#[cfg(feature = "web")]
pub mod web_api;
#[cfg(all(target_arch = "wasm32", feature = "web"))]
pub use web_api::{WebAppExt, WebRuntimeControl};
