//! Platform validation policy for synchronous resource constructors.
//!
//! Native scopes resolve synchronously. Web constructors run under the async
//! device-initialization scope, then use the device's runtime error handler.
//! A synchronous constructor must never block a browser event loop.
pub(crate) struct ValidationScope {
    #[cfg(not(target_arch = "wasm32"))]
    scope: wgpu::ErrorScopeGuard,
}

impl ValidationScope {
    pub(crate) fn new(_device: &wgpu::Device) -> Self {
        Self {
            #[cfg(not(target_arch = "wasm32"))]
            scope: _device.push_error_scope(wgpu::ErrorFilter::Validation),
        }
    }

    pub(crate) fn finish(self) -> Option<wgpu::Error> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            pollster::block_on(self.scope.pop())
        }
        #[cfg(target_arch = "wasm32")]
        {
            None
        }
    }
}

#[cfg(all(target_arch = "wasm32", feature = "web"))]
#[derive(Clone, Default)]
pub(crate) struct WebErrors(std::sync::Arc<std::sync::Mutex<Option<String>>>);

#[cfg(all(target_arch = "wasm32", feature = "web"))]
impl WebErrors {
    pub(crate) fn attach(device: &wgpu::Device) -> Self {
        let errors = Self::default();
        let slot = errors.0.clone();
        device.on_uncaptured_error(std::sync::Arc::new(move |error| {
            if let Ok(mut first) = slot.lock() {
                first.get_or_insert_with(|| error.to_string());
            }
        }));
        errors
    }

    pub(crate) fn failure(&self) -> Option<String> {
        self.0.lock().ok().and_then(|first| first.clone())
    }
}
