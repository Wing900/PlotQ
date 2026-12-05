//! Browser runtime behind [`WebRuntimeControl`]: WebGPU canvas output only.
//!
//! The module owns platform IO — adapter/device acquisition, the canvas surface,
//! DOM input listeners and the frame clock. Geometry, ordering, text shaping and
//! GPU resources stay with [`crate::scene::Scene`] and the existing Figure
//! renderer, so a browser draw and a native draw take the same path.
//!
//! Only initialisation is asynchronous. After `run_on_canvas` resolves, every
//! method is synchronous and must run on the thread that owns the runtime, which
//! on a browser target is the main thread.

use std::cell::{Cell, RefCell};
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll};

use plotq_core::render::backends::FigureSurface;
use plotq_core::render::{OffscreenRenderer, RendererConfig};
use plotq_core::text::TextService;
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{EventTarget, HtmlCanvasElement, KeyboardEvent, MouseEvent, PointerEvent};

use crate::context::Input;
use crate::scene::Scene;
use crate::types::{AppError, Color, View};
use crate::{App, AppError as Error, FrameCtx, InitCtx, WebAppExt, WebRuntimeControl};

/// Input callbacks installed on the canvas. Every listener is removed on drop.
struct Listeners {
    target: EventTarget,
    entries: RefCell<Vec<(&'static str, Closure<dyn FnMut(web_sys::Event)>)>>,
}

impl Listeners {
    fn new(target: EventTarget) -> Self {
        Self {
            target,
            entries: RefCell::new(Vec::new()),
        }
    }

    fn add(
        &self,
        name: &'static str,
        closure: Closure<dyn FnMut(web_sys::Event)>,
    ) -> Result<(), Error> {
        self.target
            .add_event_listener_with_callback(name, closure.as_ref().unchecked_ref())
            .map_err(|error| Error::backend(format!("{error:?}")))?;
        self.entries.borrow_mut().push((name, closure));
        Ok(())
    }

    fn detach(&self) {
        for (name, closure) in self.entries.borrow_mut().drain(..) {
            let _ = self
                .target
                .remove_event_listener_with_callback(name, closure.as_ref().unchecked_ref());
        }
    }
}

/// Mutable application frame owned by one browser session.
struct Output {
    renderer: OffscreenRenderer,
    surface: FigureSurface,
    physical: [u32; 2],
    dpr: f64,
}

/// One live browser session; every owned resource is released by `dispose`.
struct Session<S, U> {
    app: App,
    state: S,
    update: U,
    scene: Scene,
    service: TextService,
    output: Output,
    input: Rc<RefCell<Input>>,
    listeners: Listeners,
    last_ms: Option<f64>,
    presented: u64,
    failure: Option<String>,
    disposed: bool,
}

impl<S, U> Session<S, U>
where
    U: FnMut(&mut S, &mut FrameCtx<'_>) -> Result<(), Error>,
{
    /// Logical canvas size in CSS pixels; input and clips use this unit.
    fn logical(&self) -> [f64; 2] {
        let dpr = self.output.dpr;
        [
            f64::from(self.output.physical[0]) / dpr,
            f64::from(self.output.physical[1]) / dpr,
        ]
    }

    /// Record the first failure and return it, so `failure()` stays stable.
    fn fail(&mut self, error: Error) -> Error {
        if self.failure.is_none() {
            self.failure = Some(error.to_string());
        }
        error
    }
}

impl<S, U> WebRuntimeControl for Session<S, U>
where
    S: 'static,
    U: FnMut(&mut S, &mut FrameCtx<'_>) -> Result<(), Error>,
{
    fn on_frame(&mut self, now_ms: f64) -> Result<(), Error> {
        if self.disposed {
            return Err(Error::input("browser runtime is disposed"));
        }
        if let Some(reason) = &self.failure {
            return Err(Error::backend(reason.clone()));
        }
        if let Err(error) = self.output.renderer.check_web_validation() {
            return Err(self.fail(Error::backend(error)));
        }
        if !now_ms.is_finite() {
            return Err(self.fail(Error::input("frame timestamp must be finite")));
        }
        let [width, height] = self.output.physical;
        if width == 0 || height == 0 {
            // A collapsed canvas presents nothing; this is not a failure.
            self.last_ms = None;
            return Ok(());
        }
        // First frame advances by zero seconds, matching the native clock.
        let delta = self
            .last_ms
            .map_or(0., |last| (now_ms - last).max(0.) / 1000.);
        self.last_ms = Some(now_ms);
        let logical = self.logical();
        let view = self.app.view;
        let outcome = {
            let input = self.input.borrow();
            let mut ctx = FrameCtx {
                scene: &mut self.scene,
                input: &input,
                view: &mut self.app.view,
                logical,
                delta: delta as f32,
                pan_applied: false,
            };
            (self.update)(&mut self.state, &mut ctx)
        };
        self.input.borrow_mut().clear_frame();
        let outcome = outcome;
        if let Err(error) = outcome {
            return Err(self.fail(error));
        }
        let output = &mut self.output;
        let presented = self.scene.draw(
            &mut output.renderer,
            Some(&mut output.surface),
            &mut self.service,
            view,
            output.physical,
            output.dpr,
        );
        output.renderer.schedule_web_validation();
        match presented {
            // Only a real encoded presentation increments the counter.
            Ok(Some(_)) => {
                self.presented += 1;
                Ok(())
            }
            Ok(None) => Ok(()),
            Err(error) => Err(self.fail(error)),
        }
    }

    fn resize(&mut self, width: u32, height: u32, dpr: f64) -> Result<(), Error> {
        if self.disposed {
            return Err(Error::input("browser runtime is disposed"));
        }
        if width == 0 || height == 0 {
            return Err(self.fail(Error::input("canvas dimensions must be positive")));
        }
        if !dpr.is_finite() || dpr <= 0. {
            return Err(self.fail(Error::input("device pixel ratio must be positive")));
        }
        // Cursor coordinates from the previous DPR are no longer valid.
        if dpr != self.output.dpr {
            self.input.borrow_mut().reset();
        }
        let resized = self.output.renderer.resize_target(width, height);
        self.output.physical = [width, height];
        self.output.dpr = dpr;
        self.last_ms = None;
        resized.map_err(|error| self.fail(Error::backend(error)))
    }

    fn frame_presented(&self) -> u64 {
        self.presented
    }

    fn failure(&self) -> Option<&str> {
        self.failure.as_deref()
    }

    fn dispose(&mut self) {
        if self.disposed {
            return;
        }
        self.disposed = true;
        self.listeners.detach();
        self.input.borrow_mut().reset();
        self.last_ms = None;
    }
}

/// Canvas size in physical pixels, with the CSS size as the fallback.
fn canvas_pixels(canvas: &HtmlCanvasElement) -> [u32; 2] {
    let width = if canvas.width() == 0 {
        canvas.client_width().max(1) as u32
    } else {
        canvas.width()
    };
    let height = if canvas.height() == 0 {
        canvas.client_height().max(1) as u32
    } else {
        canvas.height()
    };
    [width.max(1), height.max(1)]
}

/// Device pixel ratio of the owning window, defaulting to 1 without a window.
fn device_pixel_ratio() -> f64 {
    web_sys::window()
        .map(|window| window.device_pixel_ratio())
        .filter(|dpr| dpr.is_finite() && *dpr > 0.)
        .unwrap_or(1.)
}

/// Install pointer and wheel listeners that feed the shared `Input`.
fn attach_input(
    canvas: &HtmlCanvasElement,
    input: &Rc<RefCell<Input>>,
) -> Result<Listeners, Error> {
    let target: EventTarget = canvas.clone().into();
    let listeners = Listeners::new(target);
    // clientX/Y and DOMRect already use logical CSS pixels. DPR only sizes targets.
    let position = move |event: &MouseEvent| {
        let rect = event
            .current_target()
            .and_then(|target| target.dyn_into::<HtmlCanvasElement>().ok())
            .map(|canvas| canvas.get_bounding_client_rect());
        rect.map(|rect| {
            [
                f64::from(event.client_x()) - rect.left(),
                f64::from(event.client_y()) - rect.top(),
            ]
        })
    };

    let move_input = Rc::clone(input);
    let moved = Closure::<dyn FnMut(web_sys::Event)>::new(move |event: web_sys::Event| {
        let Ok(event) = event.dyn_into::<PointerEvent>() else {
            return;
        };
        let mut state = move_input.borrow_mut();
        if let Some(point) = position(&event.into()) {
            state.cursor = Some(point);
        }
    });
    listeners.add("pointermove", moved)?;

    let down_input = Rc::clone(input);
    let down_canvas = canvas.clone();
    let down = Closure::<dyn FnMut(web_sys::Event)>::new(move |event: web_sys::Event| {
        let Ok(event) = event.dyn_into::<PointerEvent>() else {
            return;
        };
        // Capture is best-effort; browsers can refuse it after pointer cancellation.
        let _ = down_canvas.set_pointer_capture(event.pointer_id());
        let mut state = down_input.borrow_mut();
        if let Some(button) = button_from_dom(event.button()) {
            state.mouse.insert(button);
        }
        if let Some(point) = event.dyn_ref::<MouseEvent>().and_then(position) {
            state.cursor = Some(point);
        }
    });
    listeners.add("pointerdown", down)?;

    let up_input = Rc::clone(input);
    let up = Closure::<dyn FnMut(web_sys::Event)>::new(move |event: web_sys::Event| {
        let Ok(event) = event.dyn_into::<PointerEvent>() else {
            return;
        };
        let mut state = up_input.borrow_mut();
        if let Some(button) = button_from_dom(event.button()) {
            state.mouse.remove(&button);
        }
        if let Some(point) = event.dyn_ref::<MouseEvent>().and_then(position) {
            state.cursor = Some(point);
        }
    });
    listeners.add("pointerup", up)?;

    for name in ["pointercancel", "lostpointercapture"] {
        let released = Rc::clone(input);
        listeners.add(
            name,
            Closure::<dyn FnMut(web_sys::Event)>::new(move |_| {
                released.borrow_mut().mouse.clear();
            }),
        )?;
    }

    let leave_input = Rc::clone(input);
    let left = Closure::<dyn FnMut(web_sys::Event)>::new(move |_event: web_sys::Event| {
        let mut state = leave_input.borrow_mut();
        state.cursor = None;
    });
    listeners.add("pointerleave", left)?;

    // Wheel zoom is expressed in logical pixels: the shared handler divides by
    // 40, so one notch equals 40 logical pixels of a 100-pixel delimiter.
    let wheel_input = Rc::clone(input);
    let wheel = Closure::<dyn FnMut(web_sys::Event)>::new(move |event: web_sys::Event| {
        let Ok(event) = event.dyn_into::<web_sys::WheelEvent>() else {
            return;
        };
        let mut state = wheel_input.borrow_mut();
        state.wheel += f64::from(event.delta_y()) / 40.;
    });
    listeners.add("wheel", wheel)?;

    let keys = Rc::clone(input);
    let keys_down = Rc::clone(&keys);
    let key_down = Closure::<dyn FnMut(web_sys::Event)>::new(move |event: web_sys::Event| {
        let Ok(event) = event.dyn_into::<KeyboardEvent>() else {
            return;
        };
        if let Some(key) = code_from_dom(&event.code()) {
            keys_down.borrow_mut().keys.insert(key);
        }
    });
    listeners.add("keydown", key_down)?;

    let key_up = Closure::<dyn FnMut(web_sys::Event)>::new(move |event: web_sys::Event| {
        let Ok(event) = event.dyn_into::<KeyboardEvent>() else {
            return;
        };
        if let Some(key) = code_from_dom(&event.code()) {
            keys.borrow_mut().keys.remove(&key);
        }
    });
    listeners.add("keyup", key_up)?;

    Ok(listeners)
}

fn button_from_dom(button: i16) -> Option<crate::MouseButton> {
    use crate::MouseButton;
    match button {
        0 => Some(MouseButton::Left),
        1 => Some(MouseButton::Middle),
        2 => Some(MouseButton::Right),
        3 => Some(MouseButton::Back),
        4 => Some(MouseButton::Forward),
        other => u16::try_from(other).ok().map(MouseButton::Other),
    }
}

/// Map a DOM `KeyboardEvent.code` to the physical `KeyCode` the context exposes.
fn code_from_dom(code: &str) -> Option<crate::KeyCode> {
    match code {
        "ArrowLeft" => Some(crate::KeyCode::ArrowLeft),
        "ArrowRight" => Some(crate::KeyCode::ArrowRight),
        "ArrowUp" => Some(crate::KeyCode::ArrowUp),
        "ArrowDown" => Some(crate::KeyCode::ArrowDown),
        "Space" => Some(crate::KeyCode::Space),
        "Escape" => Some(crate::KeyCode::Escape),
        "Enter" => Some(crate::KeyCode::Enter),
        "ShiftLeft" => Some(crate::KeyCode::ShiftLeft),
        "ShiftRight" => Some(crate::KeyCode::ShiftRight),
        _ => None,
    }
}

/// Single-shot future that resolves after the browser `request_device` call.
struct Init {
    state: InitState,
}

enum InitState {
    Preparing,
    Failed(Error),
    Ready(Box<dyn WebRuntimeControl>),
}

impl Future for Init {
    type Output = Result<Box<dyn WebRuntimeControl>, Error>;

    fn poll(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<Self::Output> {
        let this = self.get_mut();
        match std::mem::replace(&mut this.state, InitState::Preparing) {
            InitState::Preparing => Poll::Pending,
            InitState::Failed(error) => Poll::Ready(Err(error)),
            InitState::Ready(runtime) => Poll::Ready(Ok(runtime)),
        }
    }
}

impl App {
    /// Browser canvas entry. See [`WebAppExt::run_on_canvas`].
    fn browser_run<S, I, U>(
        self,
        canvas: HtmlCanvasElement,
        setup: I,
        update: U,
    ) -> Pin<Box<dyn Future<Output = Result<Box<dyn WebRuntimeControl>, Error>>>>
    where
        S: 'static,
        I: FnOnce(&mut InitCtx<'_>) -> Result<S, Error> + 'static,
        U: FnMut(&mut S, &mut FrameCtx<'_>) -> Result<(), Error> + 'static,
    {
        Box::pin(async move {
            let mut app = self;
            app.validate()?;
            let [width, height] = canvas_pixels(&canvas);
            let dpr = device_pixel_ratio();
            // Browser initialisation is asynchronous; nothing waits or blocks.
            let (renderer, surface) = OffscreenRenderer::open_web_canvas(
                RendererConfig::new(width, height, app.background.0),
                &canvas,
            )
            .await
            .map_err(Error::backend)?;
            let service = crate::fonts::web_service(&app.fonts)?;
            let mut scene = Scene::new()?;
            let state = setup(&mut InitCtx { scene: &mut scene })?;
            scene.rebuild_order();
            let input = Rc::new(RefCell::new(Input::default()));
            let listeners = attach_input(&canvas, &input)?;
            let session = Session {
                app,
                state,
                update,
                scene,
                service,
                output: Output {
                    renderer,
                    surface,
                    physical: [width, height],
                    dpr,
                },
                input,
                listeners,
                last_ms: None,
                presented: 0,
                failure: None,
                disposed: false,
            };
            Ok(Box::new(session) as Box<dyn WebRuntimeControl>)
        })
    }
}

impl WebAppExt for App {
    fn run_on_canvas<S: 'static, I, U>(
        self,
        canvas: HtmlCanvasElement,
        setup: I,
        update: U,
    ) -> impl Future<Output = Result<Box<dyn WebRuntimeControl>, Error>>
    where
        I: FnOnce(&mut InitCtx<'_>) -> Result<S, Error> + 'static,
        U: FnMut(&mut S, &mut FrameCtx<'_>) -> Result<(), Error> + 'static,
    {
        self.browser_run(canvas, setup, update)
    }
}
