//! Device and buffer lifecycle for the experiment.
//!
//! Creates one `wgpu::Device`/`Queue` and the four shared target buffers the
//! product uses (`points`, `run_ids`, `uniforms`, `descriptors`). Sizes come
//! from `input::buffer_size`, which mirrors `render/buffer_arena/mod.rs`.
//!
//! This module owns allocation only. It never encodes copies and never reads
//! back; both live in `upload.rs` and `correctness.rs` so their cost stays out
//! of the timed endpoints.

use crate::input::SceneSpec;
use crate::input::{Target, buffer_size};

/// One device plus the shared target buffers.
pub struct Resources {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub targets: [wgpu::Buffer; 4],
    pub sizes: [u64; 4],
    pub adapter: String,
}

impl Resources {
    /// Open a headless DX12 device and allocate the four target buffers.
    pub fn new(scene: &SceneSpec) -> Result<Self, String> {
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        descriptor.backends = wgpu::Backends::DX12;
        let instance = wgpu::Instance::new(descriptor);
        let adapters = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::DX12));
        let adapter = adapters
            .into_iter()
            .find(|adapter| {
                matches!(
                    adapter.get_info().device_type,
                    wgpu::DeviceType::IntegratedGpu | wgpu::DeviceType::DiscreteGpu
                )
            })
            .ok_or("no hardware DX12 integrated/discrete adapter found")?;
        let adapter_name = adapter.get_info().name;
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("c04 upload batching device"),
            required_features: wgpu::Features::empty(),
            ..Default::default()
        }))
        .map_err(|error| format!("device request failed: {error}"))?;

        let mut targets = Vec::with_capacity(4);
        let mut sizes = [0u64; 4];
        for target in Target::ALL {
            let size = buffer_size(target, scene).max(4);
            sizes[target.index()] = size;
            targets.push(device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(target.label()),
                size,
                usage: wgpu::BufferUsages::COPY_DST
                    | wgpu::BufferUsages::COPY_SRC
                    | wgpu::BufferUsages::STORAGE
                    | wgpu::BufferUsages::UNIFORM,
                mapped_at_creation: false,
            }));
        }
        let targets: [wgpu::Buffer; 4] = targets
            .try_into()
            .map_err(|_| "target buffer count mismatch".to_string())?;
        Ok(Self {
            device,
            queue,
            targets,
            sizes,
            adapter: adapter_name,
        })
    }

    pub fn target(&self, target: Target) -> &wgpu::Buffer {
        &self.targets[target.index()]
    }

    /// Block until every submitted command has completed. Used between timed
    /// runs so one arm does not inherit another arm's outstanding work.
    pub fn drain(&self) {
        let _ = self.device.poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: None,
        });
    }
}
