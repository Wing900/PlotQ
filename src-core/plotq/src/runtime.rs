use crate::{
    FontManifest,
    context::{FrameCtx, Input},
    init::InitCtx,
    scene::Scene,
    types::*,
};
use plotq_core::{
    render::{OffscreenRenderer, RendererConfig, backends::FigureSurface},
    text::TextService,
};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::{ElementState, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::PhysicalKey,
    window::{Window, WindowId},
};

/// Native window application. Construction performs no GPU initialization.
pub struct App {
    title: String,
    pub(crate) size: [u32; 2],
    pub(crate) view: View,
    pub(crate) fonts: crate::fonts::FontSource,
    pub(crate) background: Color,
}
impl App {
    /// Window title and initial client size in logical pixels.
    pub fn new(title: impl Into<String>, width: u32, height: u32) -> Self {
        Self {
            title: title.into(),
            size: [width, height],
            view: View {
                center: [0., 0.],
                height: 10.,
            },
            fonts: crate::fonts::FontSource::Default,
            background: Color::WHITE,
        }
    }
    /// Initial equal-scale World view. Values are validated by run.
    pub fn view_world(mut self, center: [f64; 2], height: f64) -> Self {
        self.view = View { center, height };
        self
    }
    /// Override the bundled Latin font with explicit fonts, including optional CJK fallback.
    pub fn fonts(mut self, manifest: FontManifest) -> Self {
        self.fonts = crate::fonts::FontSource::Manifest(manifest);
        self
    }
    /// Embed a work-specific font. Replaces a previously supplied font manifest.
    pub fn font(mut self, font: crate::EmbeddedFont) -> Self {
        self.fonts = crate::fonts::FontSource::Embedded(font);
        self
    }
    /// Set the opaque canvas background. Alpha must be 255, checked by run.
    pub fn background(mut self, color: Color) -> Self {
        self.background = color;
        self
    }
    pub(crate) fn validate(&self) -> Result<(), AppError> {
        self.view.validate()?;
        if self.background.0[3] != 255 {
            return Err(AppError::input("canvas background must be opaque"));
        }
        if self.size.contains(&0) {
            return Err(AppError::input("canvas dimensions must be positive"));
        }
        Ok(())
    }
    /// Run setup once, then update existing objects before each drawn frame.
    /// The main thread owns the event loop. Any callback or backend error exits and returns Err.
    pub fn run<S: 'static, I, U>(self, setup: I, update: U) -> Result<(), AppError>
    where
        I: FnOnce(&mut InitCtx<'_>) -> Result<S, AppError>,
        U: FnMut(&mut S, &mut FrameCtx<'_>) -> Result<(), AppError>,
    {
        self.validate()?;
        let events = EventLoop::new().map_err(AppError::backend)?;
        let scene = Scene::new()?;
        let service = crate::fonts::service(&self.fonts)?;
        let mut handler = Handler {
            app: self,
            setup: Some(setup),
            update,
            state: None,
            scene,
            service,
            output: None,
            input: Input::default(),
            error: None,
            paused: false,
            last_frame: None,
            next_frame: Instant::now(),
        };
        events.run_app(&mut handler).map_err(AppError::backend)?;
        if let Some(error) = handler.error {
            Err(error)
        } else {
            Ok(())
        }
    }
}
struct Output {
    surface: FigureSurface,
    renderer: OffscreenRenderer,
    window: Arc<Window>,
}
struct Handler<S, I, U> {
    app: App,
    setup: Option<I>,
    update: U,
    state: Option<S>,
    scene: Scene,
    service: TextService,
    output: Option<Output>,
    input: Input,
    error: Option<AppError>,
    paused: bool,
    last_frame: Option<Instant>,
    next_frame: Instant,
}
impl<S, I, U> Handler<S, I, U>
where
    I: FnOnce(&mut InitCtx<'_>) -> Result<S, AppError>,
    U: FnMut(&mut S, &mut FrameCtx<'_>) -> Result<(), AppError>,
{
    fn fail(&mut self, events: &ActiveEventLoop, error: AppError) {
        self.error = Some(error);
        events.exit();
    }
    fn start(&mut self, events: &ActiveEventLoop) -> Result<(), AppError> {
        if self.output.is_some() {
            self.paused = false;
            self.last_frame = None;
            return Ok(());
        }
        let window = Arc::new(
            events
                .create_window(
                    Window::default_attributes()
                        .with_title(&self.app.title)
                        .with_inner_size(LogicalSize::new(self.app.size[0], self.app.size[1])),
                )
                .map_err(AppError::backend)?,
        );
        let size = window.inner_size();
        let renderer = OffscreenRenderer::new(RendererConfig::new(
            size.width.max(1),
            size.height.max(1),
            self.app.background.0,
        ))
        .map_err(AppError::backend)?;
        let surface = renderer
            .create_figure_surface(Arc::clone(&window))
            .map_err(AppError::backend)?;
        let setup = self
            .setup
            .take()
            .ok_or_else(|| AppError::input("setup already consumed"))?;
        self.state = Some(setup(&mut InitCtx {
            phase: (),
            scene: &mut self.scene,
        })?);
        self.scene.rebuild_order();
        self.output = Some(Output {
            renderer,
            surface,
            window,
        });
        Ok(())
    }
    fn redraw(&mut self) -> Result<(), AppError> {
        let Some(output) = &mut self.output else {
            return Ok(());
        };
        let size = output.window.inner_size();
        if self.paused || size.width == 0 || size.height == 0 {
            self.last_frame = None;
            return Ok(());
        }
        let now = Instant::now();
        let dt = self
            .last_frame
            .map_or(0., |last| now.duration_since(last).as_secs_f32());
        self.last_frame = Some(now);
        self.next_frame = now + Duration::from_secs_f64(1. / 60.);
        let scale = output.window.scale_factor();
        let state = self
            .state
            .as_mut()
            .ok_or_else(|| AppError::input("missing application state"))?;
        (self.update)(
            state,
            &mut FrameCtx {
                scene: &mut self.scene,
                phase: crate::context::FrameState {
                    input: &self.input,
                    view: &mut self.app.view,
                    logical: [
                        f64::from(size.width) / scale,
                        f64::from(size.height) / scale,
                    ],
                    delta: dt,
                    pan_applied: false,
                },
            },
        )?;
        self.input.clear_frame();
        self.scene.draw(
            &mut output.renderer,
            Some(&mut output.surface),
            &mut self.service,
            self.app.view,
            [size.width, size.height],
            scale,
        )?;
        Ok(())
    }
    fn handle_event(
        &mut self,
        events: &ActiveEventLoop,
        event: WindowEvent,
    ) -> Result<(), AppError> {
        match event {
            WindowEvent::CloseRequested => events.exit(),
            WindowEvent::RedrawRequested => self.redraw()?,
            WindowEvent::Resized(size) => {
                self.last_frame = None;
                if size.width > 0 && size.height > 0 {
                    if let Some(output) = &mut self.output {
                        output
                            .renderer
                            .resize_target(size.width, size.height)
                            .map_err(AppError::backend)?;
                    }
                }
            }
            WindowEvent::ScaleFactorChanged { .. } => {
                // Cursor coordinates from the previous DPI are no longer valid.
                self.input.reset();
                self.last_frame = None;
                if let Some(output) = &mut self.output {
                    let size = output.window.inner_size();
                    if size.width > 0 && size.height > 0 {
                        output
                            .renderer
                            .resize_target(size.width, size.height)
                            .map_err(AppError::backend)?;
                    }
                }
            }
            WindowEvent::Occluded(paused) => {
                self.paused = paused;
                self.last_frame = None;
                self.input.reset();
            }
            WindowEvent::Focused(false) => self.input.reset(),
            WindowEvent::CursorLeft { .. } => {
                self.input.cursor = None;
                self.input.motion = [0., 0.];
            }
            WindowEvent::CursorMoved { position, .. } => {
                if let Some(output) = &self.output {
                    let scale = output.window.scale_factor();
                    let p = [position.x / scale, position.y / scale];
                    if self.input.mouse.contains(&winit::event::MouseButton::Left) {
                        if let Some(old) = self.input.cursor {
                            self.input.motion[0] += p[0] - old[0];
                            self.input.motion[1] += p[1] - old[1];
                        }
                    }
                    self.input.cursor = Some(p);
                }
            }
            WindowEvent::MouseInput { state, button, .. } => match state {
                ElementState::Pressed => {
                    self.input.mouse.insert(button);
                }
                ElementState::Released => {
                    self.input.mouse.remove(&button);
                }
            },
            WindowEvent::MouseWheel { delta, .. } => {
                self.input.wheel += match delta {
                    MouseScrollDelta::LineDelta(_, y) => f64::from(y),
                    MouseScrollDelta::PixelDelta(p) => {
                        p.y / self.output.as_ref().map_or(1., |o| o.window.scale_factor()) / 40.
                    }
                };
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(key) = event.physical_key {
                    match event.state {
                        ElementState::Pressed => {
                            self.input.keys.insert(key);
                        }
                        ElementState::Released => {
                            self.input.keys.remove(&key);
                        }
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }
}
impl<S, I, U> ApplicationHandler for Handler<S, I, U>
where
    I: FnOnce(&mut InitCtx<'_>) -> Result<S, AppError>,
    U: FnMut(&mut S, &mut FrameCtx<'_>) -> Result<(), AppError>,
{
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if let Err(error) = self.start(events) {
            self.fail(events, error);
        }
    }
    fn suspended(&mut self, _events: &ActiveEventLoop) {
        self.paused = true;
        self.last_frame = None;
        self.input.reset();
    }
    fn window_event(&mut self, events: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if self
            .output
            .as_ref()
            .is_none_or(|output| output.window.id() != id)
        {
            return;
        }
        if let Err(error) = self.handle_event(events, event) {
            self.fail(events, error);
        }
    }
    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        if let Some(output) = &self.output {
            let size = output.window.inner_size();
            if self.paused || size.width == 0 || size.height == 0 {
                events.set_control_flow(ControlFlow::Wait);
            } else {
                if Instant::now() >= self.next_frame {
                    output.window.request_redraw();
                }
                events.set_control_flow(ControlFlow::WaitUntil(self.next_frame));
            }
        }
    }
}
