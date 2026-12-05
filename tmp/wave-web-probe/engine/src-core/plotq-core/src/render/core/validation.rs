//! Device-scoped GPU validation: blocking on desktop, deferred in a browser.

pub(crate) fn finish(device: &wgpu::Device, scope: wgpu::ErrorScopeGuard) -> Option<wgpu::Error> {
    #[cfg(not(all(target_arch = "wasm32", feature = "web")))]
    {
        let _ = device;
        pollster::block_on(scope.pop())
    }
    #[cfg(all(target_arch = "wasm32", feature = "web"))]
    {
        browser::enqueue(device, Box::pin(scope.pop()));
        None
    }
}

#[cfg(all(target_arch = "wasm32", feature = "web"))]
pub(crate) mod browser {
    use crate::render::RenderError;
    use std::{
        cell::RefCell,
        future::Future,
        pin::Pin,
        rc::{Rc, Weak},
    };

    type Pending = Pin<Box<dyn Future<Output = Option<wgpu::Error>>>>;
    #[derive(Default)]
    struct State {
        pending: RefCell<Vec<Pending>>,
        error: RefCell<Option<String>>,
    }
    thread_local! {
        static DEVICES: RefCell<Vec<(wgpu::Device, Weak<State>)>> = const { RefCell::new(Vec::new()) };
    }

    /// One owner per fresh browser device; pipeline constructors only borrow it.
    pub(crate) struct Validation {
        device: wgpu::Device,
        state: Rc<State>,
    }
    impl Validation {
        pub(crate) fn new(device: &wgpu::Device) -> Self {
            let state = Rc::new(State::default());
            DEVICES.with(|devices| {
                devices
                    .borrow_mut()
                    .push((device.clone(), Rc::downgrade(&state)))
            });
            Self {
                device: device.clone(),
                state,
            }
        }
        pub(crate) async fn flush(&self) -> Result<(), RenderError> {
            let pending = self.state.pending.take();
            resolve(&self.state, pending).await;
            self.check()
        }
        pub(crate) fn check(&self) -> Result<(), RenderError> {
            match self.state.error.borrow().as_ref() {
                Some(error) => Err(RenderError::DeviceRequest(error.clone())),
                None => Ok(()),
            }
        }
        pub(crate) fn schedule(&self) {
            let pending = self.state.pending.take();
            if pending.is_empty() {
                return;
            }
            let state = Rc::clone(&self.state);
            wasm_bindgen_futures::spawn_local(async move {
                resolve(&state, pending).await;
            });
        }
    }
    impl Drop for Validation {
        fn drop(&mut self) {
            DEVICES.with(|devices| {
                devices.borrow_mut().retain(|(device, state)| {
                    device != &self.device || !Weak::ptr_eq(state, &Rc::downgrade(&self.state))
                })
            });
        }
    }
    async fn resolve(state: &State, pending: Vec<Pending>) {
        for future in pending {
            if let Some(error) = future.await {
                let mut first = state.error.borrow_mut();
                if first.is_none() {
                    *first = Some(error.to_string());
                }
            }
        }
    }
    pub(super) fn enqueue(device: &wgpu::Device, pending: Pending) {
        let state = DEVICES
            .with(|devices| {
                devices
                    .borrow()
                    .iter()
                    .find(|(key, _)| key == device)
                    .and_then(|(_, state)| state.upgrade())
            })
            .expect("browser validation requires a device owner");
        state.pending.borrow_mut().push(pending);
    }
}
