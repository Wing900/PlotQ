//! Resident state and validity of one image inside the renderer.
//!
//! Data, LUT and params have separate lifetimes and separate validity. A LUT
//! rebuild must not invalidate the data texture, and a params change must
//! invalidate neither. Each resource tracks the revision the GPU is known to
//! hold (`resident_*`) apart from the revision the current frame staged
//! (`prepared_*`); only [`Resident::commit`] publishes the latter, so an
//! aborted frame re-uploads instead of reading bytes the GPU never received.

use super::error::ImageError;
use super::pipeline::ShaderParams;
use super::request::DataPath;
use super::resources::{Generation, ImageResident, create_resident};
use super::scene::ImageStyle;
use super::colors::LutSpec;

/// Identity of one cached image: the scene owner plus the slot generation.
///
/// The owner is part of the key so two independent scenes that both use slot 0
/// with generation 0 cannot alias each other's textures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct ImageKey {
    pub(super) owner: u64,
    pub(super) slot: u32,
}

/// One resident image and what each of its resources has received.
pub(super) struct Resident {
    pub(super) resident: ImageResident,
    pub(super) params: wgpu::Buffer,
    pub(super) bind_group: Option<wgpu::BindGroup>,
    /// Payload revision the data texture is known to hold.
    pub(super) resident_data: u64,
    /// Style revision the LUT texture is known to hold.
    pub(super) resident_lut: u64,
    /// Packed rows the LUT texture is known to hold.
    ///
    /// The revision alone cannot distinguish a norm-only restyle from a
    /// colormap swap; the bytes can, and a norm-only change must not re-upload
    /// the LUT.
    pub(super) resident_lut_bytes: LutSpec,
    /// Payload revision the last prepare staged.
    pub(super) prepared_data: u64,
    /// Style revision the last prepare staged for the LUT.
    pub(super) prepared_lut: u64,
    /// Whether the data texture holds the whole payload.
    pub(super) data_valid: bool,
    /// Whether the LUT texture holds its whole payload.
    pub(super) lut_valid: bool,
    /// Params last written, so a stable frame writes nothing.
    pub(super) last_params: Option<ShaderParams>,
    /// Frame number of the last draw that used this resident, for LRU eviction.
    pub(super) last_used: u64,
    /// Scene slot generation this resident was built for.
    ///
    /// Distinct from [`ImageResident::generation`], which identifies the
    /// texture. A recycled slot bumps the handle generation, so the two must be
    /// compared against each other, never against the texture identity.
    pub(super) slot_generation: u64,
}

impl Resident {
    /// Create the full resident set for one image.
    pub(super) fn create(
        device: &wgpu::Device,
        path: DataPath,
        rows: u32,
        cols: u32,
        style: &ImageStyle,
    ) -> Result<(Self, u32), ImageError> {
        let (resident, created) = create_resident(device, path, rows, cols, &style.lut)?;
        let params = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("PlotQ image params"),
            size: 80,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Ok((
            Self {
                resident,
                params,
                bind_group: None,
                resident_data: 0,
                resident_lut: 0,
                resident_lut_bytes: style.lut.clone(),
                prepared_data: 0,
                prepared_lut: 0,
                data_valid: false,
                lut_valid: false,
                last_params: None,
                last_used: 0,
                slot_generation: 0,
            },
            created,
        ))
    }

    /// Swap in a fresh LUT texture, keeping the data texture untouched.
    ///
    /// Only the LUT half is invalidated: the data texture and its revision
    /// survive, so a colormap swap uploads zero matrix bytes.
    pub(super) fn rebuild_lut(
        &mut self,
        device: &wgpu::Device,
        style: &ImageStyle,
    ) -> Result<(), ImageError> {
        let (texture, view) = self.resident.rebuild_lut(device, &style.lut)?;
        self.resident.lut_texture = texture;
        self.resident.lut_view = view;
        self.resident.lut_rows = style.lut.rows();
        self.resident.lut_generation = Generation::next();
        self.lut_valid = false;
        self.bind_group = None;
        Ok(())
    }

    /// Publish the staged revisions: the GPU received them.
    pub(super) fn commit(&mut self, lut: &LutSpec) {
        self.resident_data = self.prepared_data;
        self.resident_lut = self.prepared_lut;
        self.resident_lut_bytes = lut.clone();
        self.data_valid = true;
        self.lut_valid = true;
    }

    /// Drop the staged revisions: the frame was abandoned.
    ///
    /// Neither resource is trusted afterwards, so the next prepare re-uploads
    /// both. This is the only recovery that cannot read bytes the GPU never
    /// received.
    pub(super) fn abort(&mut self) {
        self.data_valid = false;
        self.lut_valid = false;
        self.last_params = None;
    }
}
