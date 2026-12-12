use crate::{context::Input, scene::Scene, *};
use plotq_core::{
    render::{OffscreenRenderer, RendererConfig},
    text::TextService,
};

/// Explicit device and pipeline ownership for a group of offscreen canvases.
pub struct GpuRuntime(plotq_core::render::GpuRuntime);

impl GpuRuntime {
    /// Initialize the GPU once. Each Canvas keeps its own scene and targets.
    pub fn new() -> Result<Self, AppError> {
        plotq_core::render::GpuRuntime::new()
            .map(Self)
            .map_err(AppError::backend)
    }
}

/// Fixed-size headless drawing session. The caller owns the loop and time.
pub struct Canvas {
    scene: Scene,
    pub(crate) renderer: OffscreenRenderer,
    fonts: TextService,
    view: View,
    pub(crate) size: [u32; 2],
    #[cfg(feature = "video-diagnostics")]
    pub(crate) profile_ready: bool,
}
impl App {
    /// Initialize once without creating a window or running an event loop.
    pub fn offscreen<S>(
        self,
        setup: impl FnOnce(&mut InitCtx<'_>) -> Result<S, AppError>,
    ) -> Result<(Canvas, S), AppError> {
        self.build_canvas(setup, OffscreenRenderer::new)
    }

    /// Reuse a device, queue and solid-line pipelines without sharing mutable scene data.
    /// The returned Canvas remains usable after the runtime handle is dropped.
    pub fn offscreen_with<S>(
        self,
        runtime: &GpuRuntime,
        setup: impl FnOnce(&mut InitCtx<'_>) -> Result<S, AppError>,
    ) -> Result<(Canvas, S), AppError> {
        self.build_canvas(setup, |config| {
            OffscreenRenderer::with_runtime(&runtime.0, config)
        })
    }

    fn build_canvas<S>(
        self,
        setup: impl FnOnce(&mut InitCtx<'_>) -> Result<S, AppError>,
        create: impl FnOnce(
            RendererConfig,
        ) -> Result<OffscreenRenderer, plotq_core::render::RenderError>,
    ) -> Result<(Canvas, S), AppError> {
        self.validate()?;
        let mut scene = Scene::new()?;
        let state = setup(&mut InitCtx {
            phase: (),
            scene: &mut scene,
        })?;
        let canvas = Canvas {
            renderer: create(RendererConfig::new(
                self.size[0],
                self.size[1],
                self.background.0,
            ))
            .map_err(AppError::backend)?,
            fonts: crate::fonts::service(&self.fonts)?,
            scene,
            view: self.view,
            size: self.size,
            #[cfg(feature = "video-diagnostics")]
            profile_ready: false,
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
            phase: crate::context::FrameState {
                input: &Input::default(),
                view: &mut self.view,
                logical: self.size.map(f64::from),
                delta: dt,
                pan_applied: false,
            },
        })
    }
    /// Submit the current objects. No readback, capture or automatic time advance.
    pub fn render(&mut self) -> Result<(), AppError> {
        #[cfg(feature = "video-diagnostics")]
        {
            self.profile_ready = false;
        }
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
    /// Diagnostic stamped render with an explicit completion wait and query read.
    /// This perturbs synchronization; compare against ordinary render/capture separately.
    #[cfg(feature = "video-diagnostics")]
    pub fn render_profiled(&mut self) -> Result<RenderTiming, AppError> {
        self.profile_ready = false;
        let mut timing = None;
        self.scene.draw_profiled(
            &mut self.renderer,
            None,
            &mut self.fonts,
            self.view,
            self.size,
            1.,
            Some(&mut timing),
        )?;
        let timing = timing.ok_or_else(|| AppError::backend("missing GPU render timing"))?;
        self.profile_ready = true;
        Ok(timing)
    }
}
