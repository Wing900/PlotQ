//! Browser embedding contract for PlotCat; native primitives stay unchanged.
//!
//! The Web implementation owns platform IO and reuses the existing scene and
//! renderer. It must not introduce alternate geometry or GPU resource models.

use std::future::Future;

use crate::{AppError, FrameCtx, InitCtx};

/// One browser-owned rendering session. All methods run on its owning thread.
pub trait WebRuntimeControl {
    /// Advance the existing scene using a monotonic performance timestamp.
    /// A successful initialization alone must not increment frame_presented.
    fn on_frame(&mut self, now_ms: f64) -> Result<(), AppError>;

    /// Width and height are physical pixels; DPR determines logical input size.
    fn resize(&mut self, width: u32, height: u32, dpr: f64) -> Result<(), AppError>;

    /// Count actual successful surface presentations, never attempted draws.
    fn frame_presented(&self) -> u64;

    /// Stable failure state, including device loss, when one is known.
    fn failure(&self) -> Option<&str>;

    /// Idempotently detach input and release the session's owned resources.
    fn dispose(&mut self);
}

/// Additive canvas entry for App; existing native run/offscreen APIs remain.
pub trait WebAppExt: Sized {
    /// Initialize the shared renderer asynchronously on a browser-owned canvas.
    fn run_on_canvas<S: 'static, I, U>(
        self,
        canvas: web_sys::HtmlCanvasElement,
        setup: I,
        update: U,
    ) -> impl Future<Output = Result<Box<dyn WebRuntimeControl>, AppError>>
    where
        I: FnOnce(&mut InitCtx<'_>) -> Result<S, AppError> + 'static,
        U: FnMut(&mut S, &mut FrameCtx<'_>) -> Result<(), AppError> + 'static;
}
