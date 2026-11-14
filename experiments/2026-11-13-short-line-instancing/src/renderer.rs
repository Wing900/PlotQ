//! Experiment-owned device, targets, buffers and frame submission.
//!
//! Device selection, target formats and the depth state are copied from the
//! product's `render/offscreen/mod.rs`, `render/depth/targets.rs` and
//! `render/depth/route.rs` so the experiment measures the same GPU work. The
//! product's depth stages are `pub(crate)`, so this module rebuilds the state
//! instead of reusing it.

use std::sync::mpsc;
use std::time::Duration;

use crate::batch::Command;
use crate::descriptors::{INSTANCE_STRIDE_BYTES, InstanceDescriptor};
use crate::pipeline::{self, InstancedPipeline};

/// Same color format as the product's depth route.
pub const COLOR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
/// Same depth format as the product's depth route.
pub const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// MSAA4, matching the product's depth route.
pub const SAMPLE_COUNT: u32 = 4;
/// Smallest buffer the experiment allocates.
const MIN_BUFFER_BYTES: u64 = 4096;
/// Wait bound for every explicit GPU wait.
const WAIT_TIMEOUT: Duration = Duration::from_secs(10);

/// One frame's color, depth and resolve attachments.
struct Targets {
    color_msaa_view: wgpu::TextureView,
    color_resolved: wgpu::Texture,
    color_resolved_view: wgpu::TextureView,
    depth_view: wgpu::TextureView,
}

impl Targets {
    fn new(device: &wgpu::Device, width: u32, height: u32) -> Result<Self, String> {
        if width == 0 || height == 0 {
            return Err("target width and height must be positive".into());
        }
        let extent = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let color_msaa = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("short-line instanced MSAA color"),
            size: extent,
            mip_level_count: 1,
            sample_count: SAMPLE_COUNT,
            dimension: wgpu::TextureDimension::D2,
            format: COLOR_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let color_msaa_view = color_msaa.create_view(&wgpu::TextureViewDescriptor::default());
        let color_resolved = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("short-line instanced resolved color"),
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: COLOR_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let color_resolved_view =
            color_resolved.create_view(&wgpu::TextureViewDescriptor::default());
        let depth = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("short-line instanced depth"),
            size: extent,
            mip_level_count: 1,
            sample_count: SAMPLE_COUNT,
            dimension: wgpu::TextureDimension::D2,
            format: DEPTH_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let depth_view = depth.create_view(&wgpu::TextureViewDescriptor::default());
        Ok(Self {
            color_msaa_view,
            color_resolved,
            color_resolved_view,
            depth_view,
        })
    }
}

/// Timestamp query resources, allocated on first use.
struct TimestampProbe {
    query_set: wgpu::QuerySet,
    resolve: wgpu::Buffer,
    staging: wgpu::Buffer,
    period_ns: f32,
}

/// Bytes written by one upload call.
#[derive(Debug, Clone, Copy, Default)]
pub struct UploadStats {
    /// Point bytes written.
    pub point_bytes: u64,
    /// Descriptor bytes written.
    pub descriptor_bytes: u64,
    /// `Queue::write_buffer` calls made.
    pub calls: u64,
    /// Buffers recreated to fit the frame.
    pub growths: u64,
}

/// One instanced short-line renderer.
pub struct ExperimentRenderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    adapter_info: wgpu::AdapterInfo,
    limits: wgpu::Limits,
    features: wgpu::Features,
    width: u32,
    height: u32,
    targets: Targets,
    pipeline: InstancedPipeline,
    bind_group: wgpu::BindGroup,
    points_buffer: wgpu::Buffer,
    points_capacity: u64,
    descriptors_buffer: wgpu::Buffer,
    descriptors_capacity: u64,
    descriptors_len: u32,
    last_submission: Option<wgpu::SubmissionIndex>,
    buffer_creations: u64,
    bind_group_creations: u64,
    growths: u64,
    timestamp_supported: bool,
    timestamp_probe: Option<TimestampProbe>,
}

impl ExperimentRenderer {
    /// Select a hardware DX12 adapter and allocate the first targets and buffers.
    pub fn new(width: u32, height: u32) -> Result<Self, String> {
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
        let adapter_info = adapter.get_info();
        let format_features = adapter.get_texture_format_features(COLOR_FORMAT);
        let multisample_ok = format_features
            .flags
            .contains(wgpu::TextureFormatFeatureFlags::MULTISAMPLE_X4)
            && format_features
                .flags
                .contains(wgpu::TextureFormatFeatureFlags::MULTISAMPLE_RESOLVE);
        if !multisample_ok {
            return Err(format!(
                "{COLOR_FORMAT:?} lacks MSAA4 resolve on this adapter"
            ));
        }
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("short-line instanced renderer"),
            required_features: timestamp_features(&adapter),
            ..Default::default()
        }))
        .map_err(|error| format!("device request failed: {error}"))?;
        let timestamp_supported = device.features().contains(
            wgpu::Features::TIMESTAMP_QUERY | wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS,
        );
        let pipeline = pipeline::create(&device, COLOR_FORMAT, DEPTH_FORMAT, SAMPLE_COUNT)?;
        let targets = Targets::new(&device, width, height)?;
        let points_buffer =
            create_storage(&device, "short-line instanced points", MIN_BUFFER_BYTES);
        let descriptors_buffer = create_storage(
            &device,
            "short-line instanced descriptors",
            MIN_BUFFER_BYTES,
        );
        let bind_group = create_bind_group(
            &device,
            &pipeline.bind_group_layout,
            &points_buffer,
            &descriptors_buffer,
        );
        let limits = device.limits();
        let features = device.features();
        Ok(Self {
            device,
            queue,
            adapter_info,
            limits,
            features,
            width,
            height,
            targets,
            pipeline,
            bind_group,
            points_buffer,
            points_capacity: MIN_BUFFER_BYTES,
            descriptors_buffer,
            descriptors_capacity: MIN_BUFFER_BYTES,
            descriptors_len: 0,
            last_submission: None,
            buffer_creations: 2,
            bind_group_creations: 1,
            growths: 0,
            timestamp_supported,
            timestamp_probe: None,
        })
    }

    /// Adapter identity.
    pub fn adapter_info(&self) -> &wgpu::AdapterInfo {
        &self.adapter_info
    }

    /// Device limits, including the storage-buffer binding ceiling.
    pub fn limits(&self) -> &wgpu::Limits {
        &self.limits
    }

    /// Enabled device features.
    pub fn features(&self) -> wgpu::Features {
        self.features
    }

    /// Whether timestamp queries are available.
    pub fn supports_timestamps(&self) -> bool {
        self.timestamp_supported
    }

    /// Target size.
    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// Recreate the attachments at a new size.
    ///
    /// Buffers, bind group and pipeline survive; only the color, depth and
    /// resolve targets are rebuilt, which is what a product resize does.
    pub fn resize(&mut self, width: u32, height: u32) -> Result<(), String> {
        if width == self.width && height == self.height {
            return Ok(());
        }
        self.targets = Targets::new(&self.device, width, height)?;
        self.width = width;
        self.height = height;
        Ok(())
    }

    /// Bytes the point buffer can hold without growing.
    pub fn points_capacity(&self) -> u64 {
        self.points_capacity
    }

    /// Bytes the descriptor buffer can hold without growing.
    pub fn descriptors_capacity(&self) -> u64 {
        self.descriptors_capacity
    }

    /// Descriptors currently resident in the descriptor buffer.
    pub fn descriptors_len(&self) -> u32 {
        self.descriptors_len
    }

    /// Buffers and bind groups created so far.
    pub fn resource_counts(&self) -> (u64, u64) {
        (self.buffer_creations, self.bind_group_creations)
    }

    /// Buffer growth events so far.
    pub fn growths(&self) -> u64 {
        self.growths
    }

    /// Bytes reserved by the three attachments (36 B per pixel at MSAA4).
    pub fn target_bytes(&self) -> u64 {
        u64::from(self.width) * u64::from(self.height) * 36
    }

    /// Upload the flat point array, growing the buffer when needed.
    pub fn upload_points(&mut self, points: &[[f32; 2]]) -> Result<UploadStats, String> {
        let bytes = std::mem::size_of_val(points) as u64;
        let mut stats = UploadStats::default();
        if bytes == 0 {
            return Ok(stats);
        }
        if bytes > self.points_capacity {
            let capacity = grow_bytes(bytes, self.storage_limit())?;
            self.points_buffer =
                create_storage(&self.device, "short-line instanced points", capacity);
            self.points_capacity = capacity;
            self.buffer_creations += 1;
            self.growths += 1;
            stats.growths += 1;
            self.rebuild_bind_group();
        }
        let data = as_bytes(points);
        self.queue.write_buffer(&self.points_buffer, 0, data);
        stats.point_bytes = bytes;
        stats.calls += 1;
        Ok(stats)
    }

    /// Upload the descriptor array, growing the buffer when needed.
    pub fn upload_descriptors(
        &mut self,
        descriptors: &[InstanceDescriptor],
    ) -> Result<UploadStats, String> {
        let bytes = descriptors.len() as u64 * u64::from(INSTANCE_STRIDE_BYTES);
        let mut stats = UploadStats::default();
        if bytes == 0 {
            // An empty upload means nothing is resident. Without this the stale
            // count survives a shrink-to-zero and `encode` validates against
            // descriptors that no longer exist.
            self.descriptors_len = 0;
            return Ok(stats);
        }
        if bytes > self.descriptors_capacity {
            let capacity = grow_bytes(bytes, self.storage_limit())?;
            self.descriptors_buffer =
                create_storage(&self.device, "short-line instanced descriptors", capacity);
            self.descriptors_capacity = capacity;
            self.buffer_creations += 1;
            self.growths += 1;
            stats.growths += 1;
            self.rebuild_bind_group();
        }
        // The descriptor struct is `#[repr(C)]` with only f32/u32 fields, so its
        // in-memory layout is already the documented 64-byte stride.
        let mut packed = Vec::with_capacity(bytes as usize);
        for descriptor in descriptors {
            packed.extend_from_slice(&descriptor.to_bytes());
        }
        self.queue
            .write_buffer(&self.descriptors_buffer, 0, &packed);
        stats.descriptor_bytes = bytes;
        stats.calls += 1;
        self.descriptors_len = descriptors.len() as u32;
        Ok(stats)
    }

    /// Encode one frame: single clear, one draw per command, resolve.
    ///
    /// Every command is validated before the pass begins, so an invalid range
    /// rejects the frame with the encoder still unbuilt. That is the failure
    /// path a product submit would take.
    pub fn encode(
        &mut self,
        commands: &[Command],
        background: [u8; 4],
        gpu_timestamps: bool,
    ) -> Result<wgpu::CommandEncoder, String> {
        for command in commands {
            let (start, end) = command.range();
            if start >= end {
                return Err(format!("command range {start}..{end} is empty or inverted"));
            }
            if end > self.descriptors_len {
                return Err(format!(
                    "command range {start}..{end} exceeds {} resident descriptors",
                    self.descriptors_len
                ));
            }
        }
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("short-line instanced encoder"),
            });
        let timestamps = gpu_timestamps && self.timestamp_supported;
        if timestamps {
            self.ensure_timestamp_probe()?;
            if let Some(probe) = self.timestamp_probe.as_ref() {
                encoder.write_timestamp(&probe.query_set, 0);
            }
        }
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("short-line instanced pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.targets.color_msaa_view,
                    depth_slice: None,
                    resolve_target: Some(&self.targets.color_resolved_view),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(encoded_clear(background)),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.targets.depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipeline.pipeline);
            pass.set_bind_group(0, &self.bind_group, &[]);
            pass.set_viewport(0.0, 0.0, self.width as f32, self.height as f32, 0.0, 1.0);
            for command in commands {
                let Some(scissor) = scissor_for(command.clip(), self.width, self.height) else {
                    continue;
                };
                let (start, end) = command.range();
                pass.set_scissor_rect(scissor.x, scissor.y, scissor.width, scissor.height);
                pass.draw(0..12, start..end);
            }
        }
        if timestamps {
            if let Some(probe) = self.timestamp_probe.as_ref() {
                encoder.write_timestamp(&probe.query_set, 1);
            }
        }
        Ok(encoder)
    }

    /// Submit one finished command buffer.
    ///
    /// `finish()` is the caller's job so both arms time the same boundary: the
    /// `Queue::submit` call alone.
    pub fn submit(&mut self, commands: wgpu::CommandBuffer) -> Result<(), String> {
        self.last_submission = Some(self.queue.submit([commands]));
        Ok(())
    }

    /// Block until the last submitted frame completes.
    pub fn wait(&mut self) -> Result<(), String> {
        let submission = self
            .last_submission
            .clone()
            .ok_or("no frame submission to wait for")?;
        self.device
            .poll(wgpu::PollType::Wait {
                submission_index: Some(submission),
                timeout: Some(WAIT_TIMEOUT),
            })
            .map_err(|error| format!("GPU wait failed: {error}"))?;
        Ok(())
    }

    /// Resolve and read the GPU timestamp pair around the last render pass.
    pub fn read_timestamps(&mut self) -> Result<Option<u64>, String> {
        let Some(probe) = self.timestamp_probe.as_ref() else {
            return Ok(None);
        };
        if probe.period_ns <= 0.0 {
            return Ok(None);
        }
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("short-line instanced timestamp encoder"),
            });
        encoder.resolve_query_set(&probe.query_set, 0..2, &probe.resolve, 0);
        encoder.copy_buffer_to_buffer(&probe.resolve, 0, &probe.staging, 0, 16);
        let submission = self.queue.submit([encoder.finish()]);
        let (sender, receiver) = mpsc::channel();
        probe
            .staging
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                let _ = sender.send(result);
            });
        self.device
            .poll(wgpu::PollType::Wait {
                submission_index: Some(submission),
                timeout: Some(WAIT_TIMEOUT),
            })
            .map_err(|error| format!("timestamp wait failed: {error}"))?;
        receiver
            .recv_timeout(WAIT_TIMEOUT)
            .map_err(|error| format!("timestamp map failed: {error}"))?
            .map_err(|error| format!("timestamp map failed: {error}"))?;
        let view = probe
            .staging
            .slice(..)
            .get_mapped_range()
            .map_err(|error| format!("timestamp range failed: {error}"))?;
        let mut values = [0_u64; 2];
        let (chunks, _) = view.as_chunks::<8>();
        for (slot, chunk) in values.iter_mut().zip(chunks) {
            *slot = u64::from_le_bytes(*chunk);
        }
        drop(view);
        probe.staging.unmap();
        let ticks = values[1].wrapping_sub(values[0]);
        let nanos = (ticks as f64 * f64::from(probe.period_ns)) as u64;
        Ok(Some(nanos))
    }

    /// Copy the resolved color target back as tightly packed RGBA8.
    pub fn readback(&self) -> Result<RenderImage, String> {
        let unpadded = self.width as usize * 4;
        let padded = unpadded.checked_add(255).ok_or("row size overflow")? / 256 * 256;
        let size = (padded as u64)
            .checked_mul(u64::from(self.height))
            .ok_or("buffer size overflow")?;
        let staging = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("short-line instanced readback"),
            size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("short-line instanced readback encoder"),
            });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &self.targets.color_resolved,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &staging,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded as u32),
                    rows_per_image: Some(self.height),
                },
            },
            wgpu::Extent3d {
                width: self.width,
                height: self.height,
                depth_or_array_layers: 1,
            },
        );
        let submission = self.queue.submit([encoder.finish()]);
        let (sender, receiver) = mpsc::channel();
        staging
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                let _ = sender.send(result);
            });
        self.device
            .poll(wgpu::PollType::Wait {
                submission_index: Some(submission),
                timeout: Some(WAIT_TIMEOUT),
            })
            .map_err(|error| format!("readback wait failed: {error}"))?;
        receiver
            .recv_timeout(WAIT_TIMEOUT)
            .map_err(|error| format!("readback map failed: {error}"))?
            .map_err(|error| format!("readback map failed: {error}"))?;
        let view = staging
            .slice(..)
            .get_mapped_range()
            .map_err(|error| format!("readback range failed: {error}"))?;
        let mut rgba = Vec::with_capacity(unpadded * self.height as usize);
        for row in view.chunks_exact(padded).take(self.height as usize) {
            rgba.extend_from_slice(&row[..unpadded]);
        }
        drop(view);
        staging.unmap();
        Ok(RenderImage {
            width: self.width,
            height: self.height,
            rgba,
        })
    }

    fn rebuild_bind_group(&mut self) {
        self.bind_group = create_bind_group(
            &self.device,
            &self.pipeline.bind_group_layout,
            &self.points_buffer,
            &self.descriptors_buffer,
        );
        self.bind_group_creations += 1;
    }

    fn storage_limit(&self) -> u64 {
        self.limits
            .max_buffer_size
            .min(self.limits.max_storage_buffer_binding_size)
    }

    fn ensure_timestamp_probe(&mut self) -> Result<(), String> {
        if self.timestamp_probe.is_some() {
            return Ok(());
        }
        let query_set = self.device.create_query_set(&wgpu::QuerySetDescriptor {
            label: Some("short-line instanced timestamps"),
            ty: wgpu::QueryType::Timestamp,
            count: 2,
        });
        let resolve = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("short-line instanced timestamp resolve"),
            size: 16,
            usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let staging = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("short-line instanced timestamp staging"),
            size: 16,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        self.timestamp_probe = Some(TimestampProbe {
            query_set,
            resolve,
            staging,
            period_ns: self.queue.get_timestamp_period(),
        });
        Ok(())
    }
}

/// One readback image.
pub struct RenderImage {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Straight RGBA8 bytes, row 0 = top row.
    pub rgba: Vec<u8>,
}

/// One integer scissor rectangle in wgpu framebuffer space.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Scissor {
    /// Left edge.
    pub x: u32,
    /// Top edge.
    pub y: u32,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
}

/// Convert one clip rectangle to a scissor, or `None` when the slot is empty.
///
/// Rules copied from `draw/clip/scissor.rs`: `left = min_x`,
/// `right = max_x`, `top = height - max_y`, `bottom = height - min_y`,
/// round with `floor(v + 0.5)` after the y flip, clamp to the target.
pub fn scissor_for(
    clip: Option<matplotlib_gx_core::draw::clip::ClipRect>,
    width: u32,
    height: u32,
) -> Option<Scissor> {
    let Some(clip) = clip else {
        return Some(Scissor {
            x: 0,
            y: 0,
            width,
            height,
        });
    };
    if clip.is_degenerate() {
        return None;
    }
    let left = round_edge(clip.min_x(), 0.0, f64::from(width));
    let right = round_edge(clip.max_x(), 0.0, f64::from(width));
    let top = round_edge(f64::from(height) - clip.max_y(), 0.0, f64::from(height));
    let bottom = round_edge(f64::from(height) - clip.min_y(), 0.0, f64::from(height));
    if right <= left || bottom <= top {
        return None;
    }
    Some(Scissor {
        x: left,
        y: top,
        width: right - left,
        height: bottom - top,
    })
}

fn round_edge(value: f64, low: f64, high: f64) -> u32 {
    let rounded = (value + 0.5).floor();
    let clamped = rounded.clamp(low, high);
    clamped as u32
}

/// Convert an opaque sRGB8 background to the encoded target clear.
pub fn encoded_clear([r, g, b, a]: [u8; 4]) -> wgpu::Color {
    wgpu::Color {
        r: f64::from(r) / 255.0,
        g: f64::from(g) / 255.0,
        b: f64::from(b) / 255.0,
        a: f64::from(a) / 255.0,
    }
}

fn timestamp_features(adapter: &wgpu::Adapter) -> wgpu::Features {
    let available = adapter.features();
    let mut requested = wgpu::Features::empty();
    if available.contains(wgpu::Features::TIMESTAMP_QUERY) {
        requested |= wgpu::Features::TIMESTAMP_QUERY;
    }
    if available.contains(wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS) {
        requested |= wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS;
    }
    requested
}

fn create_storage(device: &wgpu::Device, label: &str, size: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn create_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    points: &wgpu::Buffer,
    descriptors: &wgpu::Buffer,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("short-line instanced bind group"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: descriptors.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: points.as_entire_binding(),
            },
        ],
    })
}

fn grow_bytes(required: u64, limit: u64) -> Result<u64, String> {
    let required = required.max(4);
    if required > limit {
        return Err(format!(
            "storage buffer needs {required} bytes, device limit is {limit}"
        ));
    }
    Ok(required
        .next_power_of_two()
        .max(MIN_BUFFER_BYTES)
        .min(limit)
        .max(required))
}

fn as_bytes(points: &[[f32; 2]]) -> &[u8] {
    // SAFETY: `[f32; 2]` is plain old data with no padding, and the slice is
    // read-only for the duration of the call.
    unsafe {
        std::slice::from_raw_parts(points.as_ptr().cast::<u8>(), std::mem::size_of_val(points))
    }
}
