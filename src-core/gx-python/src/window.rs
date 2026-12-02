//! Main-thread host. Winit callbacks dispatch synchronously into Matplotlib.
use pyo3::{exceptions::PyRuntimeError, prelude::*, types::PyDict};
use std::{sync::Arc, time::Duration};
use winit::{
    application::ApplicationHandler,
    dpi::{LogicalSize, PhysicalSize},
    event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{Key, NamedKey},
    platform::pump_events::EventLoopExtPumpEvents,
    window::{Window, WindowId},
};

fn runtime(error: impl std::fmt::Display) -> PyErr {
    PyRuntimeError::new_err(error.to_string())
}

#[pyclass(unsendable, module = "matplotlib_gx._native")]
pub(crate) struct NativeWindow {
    pub(crate) window: Arc<Window>,
}

#[pymethods]
impl NativeWindow {
    fn id(&self) -> u64 {
        self.window.id().into()
    }
    fn size(&self) -> (u32, u32, f64) {
        let size = self.window.inner_size();
        (size.width, size.height, self.window.scale_factor())
    }
    fn request_redraw(&self) {
        self.window.request_redraw();
    }
    fn set_visible(&self, visible: bool) {
        self.window.set_visible(visible);
    }
    fn set_title(&self, title: &str) {
        self.window.set_title(title);
    }
    fn resize(&self, width: u32, height: u32) {
        let _ = self
            .window
            .request_inner_size(PhysicalSize::new(width, height));
    }
}

#[pyclass(unsendable, module = "matplotlib_gx._native")]
pub(crate) struct WindowHost {
    event_loop: EventLoop<()>,
}

#[pymethods]
impl WindowHost {
    #[new]
    fn new() -> PyResult<Self> {
        let event_loop = EventLoop::new().map_err(runtime)?;
        event_loop.set_control_flow(ControlFlow::Wait);
        Ok(Self { event_loop })
    }

    fn create_window(
        &mut self,
        title: &str,
        width: u32,
        height: u32,
        callback: &Bound<'_, PyAny>,
    ) -> PyResult<NativeWindow> {
        let mut app = CreateWindow {
            title,
            size: LogicalSize::new(width, height),
            result: None,
            dispatch: Dispatch {
                callback,
                error: None,
            },
        };
        self.event_loop
            .pump_app_events(Some(Duration::ZERO), &mut app);
        if let Some(error) = app.dispatch.error {
            return Err(error);
        }
        let window = app.result.ok_or_else(|| runtime("host did not resume"))??;
        Ok(NativeWindow {
            window: Arc::new(window),
        })
    }

    fn pump(&mut self, callback: &Bound<'_, PyAny>, timeout_ms: u64) -> PyResult<()> {
        let mut app = Dispatch {
            callback,
            error: None,
        };
        self.event_loop
            .pump_app_events(Some(Duration::from_millis(timeout_ms.min(50))), &mut app);
        match app.error {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }
}

struct CreateWindow<'a, 'py> {
    title: &'a str,
    // Initial Figure pixels are logical pixels. winit applies the monitor
    // scale once; subsequent resize requests already carry physical pixels.
    size: LogicalSize<u32>,
    result: Option<PyResult<Window>>,
    dispatch: Dispatch<'a, 'py>,
}
impl CreateWindow<'_, '_> {
    fn create(&mut self, event_loop: &ActiveEventLoop) {
        if self.result.is_none() {
            self.result = Some(
                event_loop
                    .create_window(
                        Window::default_attributes()
                            .with_title(self.title)
                            .with_inner_size(self.size)
                            .with_visible(false),
                    )
                    .map_err(runtime),
            );
        }
    }
}
impl ApplicationHandler for CreateWindow<'_, '_> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        self.create(event_loop);
    }
    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        self.create(event_loop);
    }
    fn window_event(&mut self, _: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if self.dispatch.error.is_none() {
            self.dispatch.error = self.dispatch.dispatch(id, event).err();
        }
    }
}

struct Dispatch<'a, 'py> {
    callback: &'a Bound<'py, PyAny>,
    error: Option<PyErr>,
}
impl Dispatch<'_, '_> {
    fn dispatch(&self, id: WindowId, event: WindowEvent) -> PyResult<()> {
        let data = PyDict::new(self.callback.py());
        let kind = match event {
            WindowEvent::CloseRequested => "close",
            WindowEvent::RedrawRequested => "draw",
            WindowEvent::Resized(size) => {
                data.set_item("width", size.width)?;
                data.set_item("height", size.height)?;
                "resize"
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                data.set_item("ratio", scale_factor)?;
                "scale"
            }
            WindowEvent::CursorMoved { position, .. } => {
                data.set_item("x", position.x)?;
                data.set_item("y", position.y)?;
                "motion"
            }
            WindowEvent::CursorEntered { .. } => "enter",
            WindowEvent::CursorLeft { .. } => "leave",
            WindowEvent::Focused(focused) => {
                data.set_item("focused", focused)?;
                "focus"
            }
            WindowEvent::ModifiersChanged(modifiers) => {
                let state = modifiers.state();
                let mut names = Vec::new();
                if state.control_key() {
                    names.push("ctrl");
                }
                if state.shift_key() {
                    names.push("shift");
                }
                if state.alt_key() {
                    names.push("alt");
                }
                if state.super_key() {
                    names.push("super");
                }
                data.set_item("modifiers", names)?;
                "modifiers"
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let button = match button {
                    MouseButton::Left => 1,
                    MouseButton::Middle => 2,
                    MouseButton::Right => 3,
                    MouseButton::Back => 8,
                    MouseButton::Forward => 9,
                    MouseButton::Other(value) => value,
                };
                data.set_item("button", button)?;
                if state == ElementState::Pressed {
                    "press"
                } else {
                    "release"
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let step = match delta {
                    MouseScrollDelta::LineDelta(_, y) => f64::from(y),
                    MouseScrollDelta::PixelDelta(p) => p.y / 120.0,
                };
                data.set_item("step", step)?;
                "scroll"
            }
            WindowEvent::KeyboardInput { event, .. } => {
                let key = match event.logical_key {
                    Key::Character(s) => s.to_string(),
                    Key::Named(named) => match named {
                        NamedKey::Escape => "escape",
                        NamedKey::Enter => "enter",
                        NamedKey::ArrowLeft => "left",
                        NamedKey::ArrowRight => "right",
                        NamedKey::ArrowUp => "up",
                        NamedKey::ArrowDown => "down",
                        NamedKey::Space => " ",
                        NamedKey::Tab => "tab",
                        NamedKey::Backspace => "backspace",
                        NamedKey::Delete => "delete",
                        NamedKey::Shift => "shift",
                        NamedKey::Control => "control",
                        NamedKey::Alt => "alt",
                        NamedKey::Super => "super",
                        _ => return Ok(()),
                    }
                    .into(),
                    _ => return Ok(()),
                };
                data.set_item("key", key)?;
                if event.state == ElementState::Pressed {
                    "key_press"
                } else {
                    "key_release"
                }
            }
            _ => return Ok(()),
        };
        data.set_item("kind", kind)?;
        self.callback.call1((u64::from(id), data))?;
        Ok(())
    }
}
impl ApplicationHandler for Dispatch<'_, '_> {
    fn resumed(&mut self, _: &ActiveEventLoop) {}
    fn window_event(&mut self, _: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if self.error.is_none() {
            self.error = self.dispatch(id, event).err();
        }
    }
}
