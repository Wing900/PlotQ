//! Retained drawing directly from Rust. See `docs/gx-app.md` in the repository.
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
#[cfg(feature = "video")]
pub use video::{VideoComplexity, VideoOptions, VideoSummary, VideoWriter};
#[cfg(test)]
mod acceptance;

pub use context::FrameCtx;
pub use init::InitCtx;
pub use matplotlib_gx_core::text::{FontFaceRecord, FontManifest, FontRole};
pub use runtime::App;
pub use types::*;
pub use winit::event::MouseButton;
pub use winit::keyboard::KeyCode;
