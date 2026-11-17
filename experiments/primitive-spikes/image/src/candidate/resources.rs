//! Resident texture resources and the experiment's upload adapter.
//!
//! The candidate primitive owns the resident textures, bind groups and the
//! small params buffer. It borrows the `Device`/`Queue` handed in by the
//! driving experiment; it never creates them, never submits and never
//! waits. The `UploadAdapter` here is the declared thin boundary to collect
//! call/byte counters; it is explicitly *not* the product Upload Collector
//! (see `integration-needs.md` for the gap).

use std::num::NonZeroU64;

use wgpu::util::DeviceExt;

use super::colors::LutSpec;
use super::request::{DataPath, ImageRequest, TexelRect};

/// Texture formats by path.
pub const RGBA8_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
pub const SCALAR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R32Float;
/// The LUT lives in one texture: (bins+3) rows of 1 RGBA8 texel.
pub const LUT_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// Counters recorded by the upload adapter; the honest numbers the report
/// shows, whether zero or not.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct UploadStats {
    /// `Queue::write_texture` calls issued.
    pub write_texture_calls: u64,
    /// CommandEncoder `copy_buffer_to_texture` calls (staging arm only).
    pub buffer_copy_calls: u64,
    /// Bytes staged for queue writes (packed rows, no padding).
    pub queue_bytes: u64,
    /// Bytes staged through padded-row staging buffers.
    pub staging_bytes: u64,
    /// Resident textures created (creation-arm proof).
    pub textures_created: u64,
    /// Bind groups created.
    pub bind_groups_created: u64,
}

/// Generation identity of a resident set; bumps on rebuild.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Generation(pub u64);

/// One resident image: textures, view, and layout facts.
pub struct ImageResident {
    /// Scalar or RGBA8 texel storage, `COPY_DST | TEXTURE_BINDING`.
    pub texture: wgpu::Texture,
    /// Flat view of `texture`.
    pub view: wgpu::TextureView,
    /// LUT texture with `bins + 3` rows, 1 texel wide.
    pub lut_texture: wgpu::Texture,
    /// View binding the LUT for fragment sampling.
    pub lut_view: wgpu::TextureView,
    /// Format actually resident.
    pub format: wgpu::TextureFormat,
    /// Row count of the data texture.
    pub rows: u32,
    /// Column count of the data texture.
    pub cols: u32,
    /// Row count of the LUT texture (`bins + 3`); a colormap swap whose
    /// bin count differs is an LUT-texture rebuild, never a data rebuild.
    pub lut_rows: u32,
    /// Monotone identity of the LUT texture; changes when it is rebuilt.
    #[allow(dead_code)] // identity retained for future LUT-only diffing
    pub lut_generation: Generation,
    /// Monotone identity; changes when either storage is rebuilt.
    pub generation: Generation,
}

impl ImageResident {
    /// Rebuild only the LUT half, keeping the data texture untouched.
    /// Returns the new LUT texture/view; caller does not move matrix
    /// bytes, which the counters prove.
    pub fn rebuild_lut(
        &self,
        device: &wgpu::Device,
        bins: u32,
        _generation: Generation,
    ) -> Result<(wgpu::Texture, wgpu::TextureView), String> {
        let lut_rows = bins + super::colors::LUT_EXTRA_BINS as u32;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("spike-image-lut"),
            size: wgpu::Extent3d {
                width: 1,
                height: lut_rows,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: LUT_FORMAT,
            usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        Ok((texture, view))
    }
}

/// Thin upload boundary: routes data into the queue while counting bytes.
///
/// This stands where the product's Upload Collector belongs. It performs no
/// batching, slot reuse or recovery; every call becomes one queue write, and
/// the staging arm pads rows to 256 bytes so `copy_buffer_to_texture` accepts
/// them as verified from wgpu-core validation.
pub struct UploadAdapter<'a> {
    queue: &'a wgpu::Queue,
    device: &'a wgpu::Device,
    encoder: Option<&'a mut wgpu::CommandEncoder>,
    stats: UploadStats,
    /// Arm switch: direct queue writes or padded staging copies.
    pub staging: bool,
}

impl<'a> UploadAdapter<'a> {
    /// Direct queue-write arm.
    pub fn queue(queue: &'a wgpu::Queue, device: &'a wgpu::Device) -> Self {
        Self {
            queue,
            device,
            encoder: None,
            stats: UploadStats::default(),
            staging: false,
        }
    }

    /// Staging-copy arm; borrows an encoder the driver later submits.
    pub fn staging(
        queue: &'a wgpu::Queue,
        device: &'a wgpu::Device,
        encoder: &'a mut wgpu::CommandEncoder,
    ) -> Self {
        Self {
            queue,
            device,
            encoder: Some(encoder),
            stats: UploadStats::default(),
            staging: true,
        }
    }

    /// Copy `packed` (contiguous rows covering exactly `rect`) into `texture`.
    ///
    /// Row-major `packed` has width `rect.width() * texel_bytes` bytes per
    /// row, no padding.
    pub fn write_region(
        &mut self,
        texture: &wgpu::Texture,
        rect: &TexelRect,
        packed: &[u8],
        texel_bytes: u32,
    ) -> Result<(), String> {
        if rect.is_empty() {
            return Ok(());
        }
        if !self.staging {
            let bytes_per_row = rect.width() * texel_bytes;
            let expected = bytes_per_row as usize * rect.height() as usize;
            if packed.len() != expected {
                return Err(format!("packed len {} != {expected}", packed.len()));
            }
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d {
                        x: rect.x0,
                        y: rect.y0,
                        z: 0,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                packed,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(bytes_per_row),
                    rows_per_image: Some(rect.height()),
                },
                wgpu::Extent3d {
                    width: rect.width(),
                    height: rect.height(),
                    depth_or_array_layers: 1,
                },
            );
            self.stats.write_texture_calls += 1;
            self.stats.queue_bytes += packed.len() as u64;
            return Ok(());
        }
        // Staging arm: pad every row up to a 256-byte multiple per
        // wgt::COPY_BYTES_PER_ROW_ALIGNMENT before a buffer-to-texture copy.
        let row_bytes = super::dirty_rect::padded_row_bytes(rect.width(), texel_bytes);
        let src_row = (rect.width() * texel_bytes) as usize;
        let total = row_bytes * rect.height() as u64;
        let mut stage = Vec::with_capacity(total as usize);
        for row in 0..rect.height() as usize {
            let src_start = row * src_row;
            stage.extend_from_slice(&packed[src_start..src_start + src_row]);
            let want = (row + 1) * row_bytes as usize;
            stage.resize(want.max(stage.len()), 0);
            if stage.len() < want {
                stage.resize(want, 0);
            }
        }
        let buffer = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("spike-image-staging"),
                contents: &stage,
                usage: wgpu::BufferUsages::COPY_SRC,
            });
        let Some(encoder) = self.encoder.as_deref_mut() else {
            return Err("staging arm requires an encoder".into());
        };
        encoder.copy_buffer_to_texture(
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(u32::try_from(row_bytes).unwrap_or(u32::MAX)),
                    rows_per_image: Some(rect.height()),
                },
            },
            wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: rect.x0,
                    y: rect.y0,
                    z: 0,
                },
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::Extent3d {
                width: rect.width(),
                height: rect.height(),
                depth_or_array_layers: 1,
            },
        );
        self.stats.buffer_copy_calls += 1;
        self.stats.staging_bytes += total;
        Ok(())
    }

    /// Counters so far.
    pub fn stats(&self) -> UploadStats {
        self.stats
    }
}

/// Create a params uniform buffer from raw contents.
pub fn params_buffer(device: &wgpu::Device, contents: &[u8]) -> wgpu::Buffer {
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("spike-image-params"),
        contents,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    })
}

/// Allocate the resident storage for a request's path.
///
/// `rows`/`cols` come from the request; the LUT texture holds `bins + 3`
/// rows. This is the only place that creates textures for an image; a
/// caller keeping the same size reuses the resident set and thereby keeps
/// `textures_created` at zero, which is the counted proof the report needs.
pub fn create_resident(
    device: &wgpu::Device,
    req: &ImageRequest,
    generation: Generation,
) -> Result<(ImageResident, UploadStats), String> {
    let (rows, cols) = req.dims;
    let max = device.limits().max_texture_dimension_2d;
    if rows > max || cols > max {
        return Err(format!("{cols}x{rows} exceeds max texture dimension {max}"));
    }
    let format = match req.path {
        DataPath::ScalarGpu => SCALAR_FORMAT,
        DataPath::Rgba8Cpu | DataPath::Rgba8User => RGBA8_FORMAT,
    };
    let usage = wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING;
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("spike-image-data"),
        size: wgpu::Extent3d {
            width: cols,
            height: rows,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let lut_rows = req.lut.bins() + super::colors::LUT_EXTRA_BINS as u32;
    let lut_texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("spike-image-lut"),
        size: wgpu::Extent3d {
            width: 1,
            height: lut_rows,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: LUT_FORMAT,
        usage,
        view_formats: &[],
    });
    let lut_view = lut_texture.create_view(&wgpu::TextureViewDescriptor::default());
    let stats = UploadStats {
        textures_created: 2,
        ..UploadStats::default()
    };
    Ok((
        ImageResident {
            texture,
            view,
            lut_texture,
            lut_view,
            format,
            rows,
            cols,
            lut_rows,
            generation,
            lut_generation: generation,
        },
        stats,
    ))
}

/// Upload the whole LUT into its texture.
///
/// This is the only data movement a LUT change requires on the GPU path;
/// the data texture, in particular, receives zero matrix bytes.
pub fn upload_lut(queue: &wgpu::Queue, lut: &LutSpec, texture: &wgpu::Texture) -> u64 {
    let rows = lut.bins() + super::colors::LUT_EXTRA_BINS as u32;
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        lut.packed(),
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(4),
            rows_per_image: Some(rows),
        },
        wgpu::Extent3d {
            width: 1,
            height: rows,
            depth_or_array_layers: 1,
        },
    );
    lut.packed().len() as u64
}

/// Byte size helper mirroring the four-byte texel invariant of both paths.
#[allow(dead_code)] // integration-facing helper for future format support
pub fn texel_bytes_of(format: wgpu::TextureFormat) -> Option<u32> {
    match format {
        RGBA8_FORMAT | SCALAR_FORMAT => Some(4),
        _ => None,
    }
}

/// Supporting helper for non-zero buffer sizes.
#[allow(dead_code)] // integration-facing helper for future format support
pub fn buffer_size(bytes: usize) -> Option<NonZeroU64> {
    u64::try_from(bytes).ok().and_then(NonZeroU64::new)
}
