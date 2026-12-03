//! Retained 2D drawing directly from Rust. See `docs/gx-app.md` in the repository.
mod context;
mod fonts;
mod runtime;
mod scene;
mod types;

pub use context::{FrameCtx, InitCtx};
pub use matplotlib_gx_core::text::{FontFaceRecord, FontManifest, FontRole};
pub use runtime::App;
pub use types::*;
pub use winit::event::MouseButton;
pub use winit::keyboard::KeyCode;
