//! The experiment's own device, target and readback.
//!
//! This is deliberately separate from the product renderer: the prototype arms
//! need to draw with their own pipelines into a target this crate owns, so a
//! prototype cannot inherit product state and a product arm cannot inherit
//! prototype state. Both prototypes use this one module, which is what makes
//! their comparison a comparison of layout and not of upload plumbing.

use std::time::Duration;

use crate::config;

/// One device, one queue, one offscreen target.
pub struct Gpu {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub adapter_info: wgpu::AdapterInfo,
    pub adapter: wgpu::Adapter,
    pub width: u32,
    pub height: u32,
    /// The target every arm draws into. `Rgba8UnormSrgb`, so a readback byte is
    /// the sRGB value the product target also stores.
    pub target: wgpu::Texture,
    pub target_view: wgpu::TextureView,
    /// Whether timestamp queries were enabled, and the period if so.
    pub timestamp_period: Option<f32>,
    pub timestamp_supported: bool,
    pub features: wgpu::Features,
}

impl Gpu {
    /// Open the DX12 adapter the product uses, with the same feature policy.
    ///
    /// Backends are pinned to DX12: mixing results from different backends into
    /// one table would be an uncontrolled variable.
    pub fn new(width: u32, height: u32) -> Result<Self, String> {
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        descriptor.backends = wgpu::Backends::DX12;
        let instance = wgpu::Instance::new(descriptor);
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: false,
            compatible_surface: None,
            apply_limit_buckets: false,
        }))
        .map_err(|error| format!("request_adapter: {error}"))?;
        let adapter_info = adapter.get_info();
        let available = adapter.features();
        let timestamp_supported = available.contains(wgpu::Features::TIMESTAMP_QUERY);
        // Ask for timestamps only when the adapter offers them. A missing
        // feature is recorded as unsupported, never faked.
        let mut wanted = wgpu::Features::empty();
        if timestamp_supported {
            wanted |= wgpu::Features::TIMESTAMP_QUERY;
        }
        if available.contains(wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS) {
            wanted |= wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS;
        }
        // Limits stay at the wgpu default, exactly as the product renderer does
        // (`..Default::default()`). Passing the adapter's reported limits would
        // *lower* the requested maximum on this device and make a 1024 edge the
        // ceiling, which is not the product's configuration.
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("gx text core route"),
            required_features: wanted,
            ..Default::default()
        }))
        .map_err(|error| format!("request_device: {error}"))?;

        let target = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("experiment target"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: config::SAMPLE_COUNT,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let target_view = target.create_view(&wgpu::TextureViewDescriptor::default());
        let timestamp_period = if timestamp_supported {
            Some(queue.get_timestamp_period())
        } else {
            None
        };
        Ok(Self {
            device,
            queue,
            adapter_info,
            adapter,
            width,
            height,
            target,
            target_view,
            timestamp_period,
            timestamp_supported,
            features: wanted,
        })
    }

    /// Limits that decide whether an atlas can exist at all.
    ///
    /// Printed once per run: a size refusal is otherwise indistinguishable from a
    /// device limit, and this experiment must be able to tell them apart.
    pub fn limits_summary(&self) -> String {
        let limits = self.device.limits();
        format!(
            "max_texture_dimension_2d={} max_bind_groups={} max_storage_buffer_binding_size={}              max_buffer_size={}",
            limits.max_texture_dimension_2d,
            limits.max_bind_groups,
            limits.max_storage_buffer_binding_size,
            limits.max_buffer_size,
        )
    }

    /// One line describing the device, written into the manifest.
    pub fn describe(&self) -> String {
        format!(
            "{} | backend={:?} | driver={} {} | device_type={:?} | timestamps={} period={:?}",
            self.adapter_info.name,
            self.adapter_info.backend,
            self.adapter_info.driver,
            self.adapter_info.driver_info,
            self.adapter_info.device_type,
            self.timestamp_supported,
            self.timestamp_period,
        )
    }

    /// Clear the target to white, the same background the product benchmark uses.
    pub fn clear_target(&self, encoder: &mut wgpu::CommandEncoder) {
        let _pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("clear"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &self.target_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color {
                        r: 1.0,
                        g: 1.0,
                        b: 1.0,
                        a: 1.0,
                    }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
    }

    /// Wait for every submission so far. Uses one explicit wait, as the product
    /// benchmark's completion endpoint does.
    pub fn wait_idle(&self) -> Result<(), String> {
        self.device
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: Some(Duration::from_secs(60)),
            })
            .map_err(|error| format!("device poll: {error}"))?;
        Ok(())
    }

    /// Copy the target back to host memory as tightly packed RGBA8 rows.
    pub fn read_target(&self) -> Result<Vec<u8>, String> {
        self.wait_idle()?;
        let unpadded = self.width * 4;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded = unpadded.div_ceil(align) * align;
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("target readback"),
            size: u64::from(padded) * u64::from(self.height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("readback"),
            });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &self.target,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded),
                    rows_per_image: Some(self.height),
                },
            },
            wgpu::Extent3d {
                width: self.width,
                height: self.height,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit(Some(encoder.finish()));
        self.wait_idle()?;

        let slice = buffer.slice(..);
        let (sender, receiver) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = sender.send(result);
        });
        self.wait_idle()?;
        match receiver.recv_timeout(Duration::from_secs(30)) {
            Ok(Ok(())) => {}
            Ok(Err(error)) => return Err(format!("map_async: {error}")),
            Err(error) => return Err(format!("map_async timeout: {error}")),
        }
        let mapped = slice.get_mapped_range().map_err(|error| format!("mapped range: {error}"))?;
        let mut out = Vec::with_capacity(unpadded as usize * self.height as usize);
        for row in 0..self.height {
            let start = (row * padded) as usize;
            out.extend_from_slice(&mapped[start..start + unpadded as usize]);
        }
        drop(mapped);
        buffer.unmap();
        Ok(out)
    }
}

/// Pixel-by-pixel comparison of two RGBA images of the same size.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageDiff {
    pub width: u32,
    pub height: u32,
    /// Pixels with at least one differing channel.
    pub differing_pixels: u64,
    /// Largest absolute channel difference.
    pub max_abs_diff: u8,
    /// First differing pixel, row-major, or `None` when identical.
    pub first_difference: Option<(u32, u32)>,
}

impl ImageDiff {
    /// Compare two images. A size mismatch is an error, not a diff.
    pub fn compare(a: &[u8], b: &[u8], width: u32, height: u32) -> Result<Self, String> {
        let expected = width as usize * height as usize * 4;
        if a.len() != expected || b.len() != expected {
            return Err(format!(
                "image size mismatch: expected {expected} bytes, got {} and {}",
                a.len(),
                b.len()
            ));
        }
        let mut differing = 0u64;
        let mut max_abs = 0u8;
        let mut first = None;
        for pixel in 0..(width as usize * height as usize) {
            let base = pixel * 4;
            let mut differs = false;
            for channel in 0..4 {
                let delta = a[base + channel].abs_diff(b[base + channel]);
                if delta != 0 {
                    differs = true;
                    max_abs = max_abs.max(delta);
                }
            }
            if differs {
                differing += 1;
                if first.is_none() {
                    first = Some((
                        (pixel as u32) % width,
                        (pixel as u32) / width,
                    ));
                }
            }
        }
        Ok(Self {
            width,
            height,
            differing_pixels: differing,
            max_abs_diff: max_abs,
            first_difference: first,
        })
    }

    /// Whether the two images are identical.
    pub fn is_identical(&self) -> bool {
        self.differing_pixels == 0
    }
}

/// Bounding box of everything that is not the background colour.
///
/// `background` is compared per channel. An image with no ink returns `None`.
pub fn ink_bbox(image: &[u8], width: u32, height: u32, background: [u8; 4]) -> Option<[u32; 4]> {
    let mut min_x = width;
    let mut min_y = height;
    let mut max_x = 0u32;
    let mut max_y = 0u32;
    let mut found = false;
    for y in 0..height {
        for x in 0..width {
            let base = ((y * width + x) * 4) as usize;
            let pixel = &image[base..base + 4];
            if pixel != background {
                found = true;
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
    }
    found.then_some([min_x, min_y, max_x, max_y])
}

/// Write an RGBA image as a PNG without pulling in an image crate.
///
/// A minimal PNG encoder: IHDR, IDAT with zlib "stored" blocks, IEND. It is
/// deliberately dumb — the images are evidence, not product output, and a
/// dependency would need new lock entries.
pub fn write_png(path: &std::path::Path, rgba: &[u8], width: u32, height: u32) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    // Raw scanlines with filter byte 0.
    let mut raw = Vec::with_capacity((width as usize * 4 + 1) * height as usize);
    for row in 0..height as usize {
        raw.push(0u8);
        let start = row * width as usize * 4;
        raw.extend_from_slice(&rgba[start..start + width as usize * 4]);
    }
    let mut zlib = vec![0x78u8, 0x01];
    let mut offset = 0usize;
    while offset < raw.len() {
        let block = (raw.len() - offset).min(65_535);
        let is_last = offset + block == raw.len();
        zlib.push(if is_last { 1 } else { 0 });
        zlib.extend_from_slice(&(block as u16).to_le_bytes());
        zlib.extend_from_slice(&(!(block as u16)).to_le_bytes());
        zlib.extend_from_slice(&raw[offset..offset + block]);
        offset += block;
    }
    let mut adler_a: u32 = 1;
    let mut adler_b: u32 = 0;
    for &byte in &raw {
        adler_a = (adler_a + u32::from(byte)) % 65_521;
        adler_b = (adler_b + adler_a) % 65_521;
    }
    let adler = (adler_b << 16) | adler_a;
    zlib.extend_from_slice(&adler.to_be_bytes());

    let mut png = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]); // 8-bit RGBA, deflate, no filter, no interlace
    push_chunk(&mut png, b"IHDR", &ihdr);
    push_chunk(&mut png, b"IDAT", &zlib);
    push_chunk(&mut png, b"IEND", &[]);
    std::fs::write(path, png)
}

fn push_chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let mut crc = Crc32::new();
    crc.update(kind);
    crc.update(data);
    out.extend_from_slice(&crc.finish().to_be_bytes());
}

/// CRC-32 as PNG requires it.
struct Crc32 {
    table: [u32; 256],
    value: u32,
}

impl Crc32 {
    fn new() -> Self {
        let mut table = [0u32; 256];
        for (index, slot) in table.iter_mut().enumerate() {
            let mut c = index as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            }
            *slot = c;
        }
        Self {
            table,
            value: 0xFFFF_FFFF,
        }
    }

    fn update(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            let index = ((self.value ^ u32::from(byte)) & 0xFF) as usize;
            self.value = self.table[index] ^ (self.value >> 8);
        }
    }

    fn finish(&self) -> u32 {
        self.value ^ 0xFFFF_FFFF
    }
}
