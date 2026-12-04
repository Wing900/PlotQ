use crate::{context::Input, scene::Scene, *};
use matplotlib_gx_core::{
    render::{OffscreenRenderer, RendererConfig},
    text::TextService,
};

/// Fixed-size headless drawing session. The caller owns the loop and time.
pub struct Canvas {
    scene: Scene,
    pub(crate) renderer: OffscreenRenderer,
    fonts: TextService,
    view: View,
    pub(crate) size: [u32; 2],
}
impl App {
    /// Initialize once without creating a window or running an event loop.
    pub fn offscreen<S>(
        self,
        setup: impl FnOnce(&mut InitCtx<'_>) -> Result<S, AppError>,
    ) -> Result<(Canvas, S), AppError> {
        self.validate()?;
        let mut scene = Scene::new()?;
        let state = setup(&mut InitCtx { scene: &mut scene })?;
        let canvas = Canvas {
            renderer: OffscreenRenderer::new(RendererConfig::new(
                self.size[0],
                self.size[1],
                self.background.0,
            ))
            .map_err(AppError::backend)?,
            fonts: crate::fonts::service(&self.fonts)?,
            scene,
            view: self.view,
            size: self.size,
        };
        Ok((canvas, state))
    }
}
impl Canvas {
    /// Update existing objects using the caller's explicit nonnegative time step.
    pub fn update(
        &mut self,
        dt: f32,
        update: impl FnOnce(&mut FrameCtx<'_>) -> Result<(), AppError>,
    ) -> Result<(), AppError> {
        crate::context::nonnegative(f64::from(dt))?;
        update(&mut FrameCtx {
            scene: &mut self.scene,
            input: &Input::default(),
            view: &mut self.view,
            logical: self.size.map(f64::from),
            delta: dt,
            pan_applied: false,
        })
    }
    /// Submit the current objects. No readback, capture or automatic time advance.
    pub fn render(&mut self) -> Result<(), AppError> {
        self.scene.draw(
            &mut self.renderer,
            None,
            &mut self.fonts,
            self.view,
            self.size,
            1.,
        )?;
        Ok(())
    }
}
