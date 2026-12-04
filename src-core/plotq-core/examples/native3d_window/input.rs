//! Window-only capture boundaries; all coordinates remain physical pixels.
#[cfg(test)]
use super::PhysicalSize;
use super::picking;
#[derive(Clone, Copy)]
pub(super) enum Boundary {
    Focus,
    Resize,
    Scale,
    Occluded,
    Close,
}
pub(super) fn cancel_capture(
    _boundary: Boundary,
    demo: Option<&mut picking::Demo>,
    drag: &mut bool,
    cursor: &mut Option<(f64, f64)>,
) {
    *drag = false;
    *cursor = None;
    if let Some(demo) = demo {
        demo.cancel();
    }
}
/// The latest absolute winit pointer sample is hover metadata, never queued
/// movement. Focus may change without another CursorMoved at the same position.
/// Restore only if client origin, physical size and scale are unchanged.
#[derive(Clone, Copy)]
pub(super) struct PointerHint {
    pub pixel: (f64, f64),
    pub origin: winit::dpi::PhysicalPosition<i32>,
    pub size: winit::dpi::PhysicalSize<u32>,
    pub scale: f64,
}
impl PointerHint {
    pub fn restore(
        self,
        origin: winit::dpi::PhysicalPosition<i32>,
        size: winit::dpi::PhysicalSize<u32>,
        scale: f64,
    ) -> Option<(f64, f64)> {
        (self.origin == origin
            && self.size == size
            && self.scale == scale
            && size.width > 0
            && size.height > 0)
            .then_some(self.pixel)
    }
}
pub(super) fn current_cursor(
    window: &winit::window::Window,
    hint: Option<PointerHint>,
) -> Option<(f64, f64)> {
    hint?.restore(
        window.inner_position().ok()?,
        window.inner_size(),
        window.scale_factor(),
    )
}
#[cfg(test)]
#[path = "input_tests.rs"]
mod tests;
