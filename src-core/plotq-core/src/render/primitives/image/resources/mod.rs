//! Resident textures, their generations and the LUT's independent lifetime.
//!
//! One image owns one data texture and one LUT texture. The two have separate
//! identities: a colormap whose bin count changes rebuilds only the LUT, and a
//! view or norm change rebuilds neither. Every texture is created here and
//! nowhere else, so `textures_created` is a real count rather than a guess.

use std::sync::atomic::{AtomicU64, Ordering};

use super::colors::LutSpec;
use super::error::ImageError;
use super::request::DataPath;

/// Format of the LUT texture: `(bins + 3)` rows of one RGBA8 texel.
pub const LUT_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// Monotone identity of one resident resource set.
///
/// Drawn from a process-wide counter so two renderers cannot alias each
/// other's bind-group caches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Generation(pub u64);

impl Generation {
    /// Next identity in this process.
    pub fn next() -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        Self(COUNTER.fetch_add(1, Ordering::Relaxed) + 1)
    }
}

/// One resident image: data texture, LUT texture and the facts that decide a
/// rebuild.
pub struct ImageResident {
    /// Scalar or RGBA8 texel storage.
    pub texture: wgpu::Texture,
    /// Flat view of `texture`.
    pub view: wgpu::TextureView,
    /// LUT texture, `bins + 3` rows tall.
    pub lut_texture: wgpu::Texture,
    /// View binding the LUT.
    pub lut_view: wgpu::TextureView,
    /// Format actually resident.
    pub format: wgpu::TextureFormat,
    /// Row count of the data texture.
    pub rows: u32,
    /// Column count of the data texture.
    pub cols: u32,
    /// Row count of the LUT texture.
    pub lut_rows: u32,
    /// Identity of the data texture; changes only when it is rebuilt.
    pub generation: Generation,
    /// Identity of the LUT texture; changes only when it is rebuilt.
    pub lut_generation: Generation,
}

impl ImageResident {
    /// Whether `path` and `dims` still describe this resident set.
    pub fn matches(&self, path: DataPath, rows: u32, cols: u32) -> bool {
        self.rows == rows && self.cols == cols && self.format == path.format()
    }

    /// Whether `lut` needs a different LUT texture height.
    pub fn lut_rows_match(&self, lut: &LutSpec) -> bool {
        self.lut_rows == lut.rows()
    }

    /// Rebuild only the LUT half, keeping the data texture untouched.
    ///
    /// The caller swaps the returned pair into the resident and bumps
    /// `lut_generation`; the data texture and its view survive, which is what
    /// keeps a colormap swap at zero matrix bytes.
    pub fn rebuild_lut(
        &self,
        device: &wgpu::Device,
        lut: &LutSpec,
    ) -> Result<(wgpu::Texture, wgpu::TextureView), ImageError> {
        let texture = create_lut_texture(device, lut.rows())?;
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        Ok((texture, view))
    }
}

/// Create the resident storage for one image.
///
/// Returns the resident plus the number of textures created, so the caller can
/// report a real creation count.
pub fn create_resident(
    device: &wgpu::Device,
    path: DataPath,
    rows: u32,
    cols: u32,
    lut: &LutSpec,
) -> Result<(ImageResident, u32), ImageError> {
    let max = device.limits().max_texture_dimension_2d;
    if cols > max || rows > max {
        return Err(ImageError::DimensionLimit {
            width: cols,
            height: rows,
            max,
        });
    }
    let format = path.format();
    let usage = wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING;
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("PlotQ image data"),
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
    let lut_texture = create_lut_texture(device, lut.rows())?;
    let lut_view = lut_texture.create_view(&wgpu::TextureViewDescriptor::default());
    Ok((
        ImageResident {
            texture,
            view,
            lut_texture,
            lut_view,
            format,
            rows,
            cols,
            lut_rows: lut.rows(),
            generation: Generation::next(),
            lut_generation: Generation::next(),
        },
        2,
    ))
}

fn create_lut_texture(device: &wgpu::Device, rows: u32) -> Result<wgpu::Texture, ImageError> {
    let max = device.limits().max_texture_dimension_2d;
    if rows > max {
        return Err(ImageError::DimensionLimit {
            width: 1,
            height: rows,
            max,
        });
    }
    Ok(device.create_texture(&wgpu::TextureDescriptor {
        label: Some("PlotQ image lut"),
        size: wgpu::Extent3d {
            width: 1,
            height: rows,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: LUT_FORMAT,
        usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    }))
}
