//! The two prototype arms' shared resources.
//!
//! Both arms draw with the same atlas, the same sampler, the same target format,
//! the same clip rule and the same upload strategy, so a comparison between them
//! isolates instance layout and bucket selection. Only the per-frame data differs.
//!
//! # Why an adapter is needed at all
//!
//! The product's `FrameUploads` is crate-private, so an experiment cannot reuse
//! it. This module is that minimum uploader, used by **both** prototype arms —
//! never by one of them — so no result claims a product upload path.
//!
//! # Atlas identity
//!
//! The mask for a glyph comes from the product's own `TextService::raster`
//! through the same `RasterKey` the resident path builds, including the rule that
//! a horizontal label rasterises through the Zero Y bucket. Two arms that
//! rasterised differently would differ for a reason unrelated to layout.

use std::collections::HashMap;

use matplotlib_gx_core::text::{RasterKey, SubpixelBucket, TextService};

use crate::descriptors::{FamilyHandle, FamilyKey};

/// One placed mask.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AtlasEntry {
    /// Placement inside the mask texture, in pixels.
    pub placement: matplotlib_gx_core::render::primitives::text::resident::Placement,
    /// Horizontal bearing of the bitmap's left edge from the glyph origin.
    pub left: i32,
    /// Vertical bearing of the bitmap's top edge, positive upward.
    pub top: i32,
    /// Bitmap width, in pixels.
    pub width: u32,
    /// Bitmap height, in pixels.
    pub height: u32,
}

/// A mask atlas for the prototype arms.
///
/// Placement uses the product's `ShelfPacker` so both arms and the capacity
/// experiment share one packer; nothing here re-invents placement.
pub struct MaskAtlas {
    packer: matplotlib_gx_core::render::primitives::text::resident::ShelfPacker,
    entries: HashMap<FamilyKey, AtlasEntry>,
    handles: HashMap<FamilyKey, FamilyHandle>,
    next_slot: u32,
    /// Accumulated mask bytes since the last `take_mask_bytes_this_frame`.
    pending_mask_bytes: u64,
    /// LSU queue for the device texture, in upload order.
    pending_uploads: Vec<PendingUpload>,
    /// Atlas generation, bumped on a resize.
    pub generation: u32,
    /// Total evictions, refused placements and growths, for the report.
    pub evictions: u64,
    pub refused: u64,
    pub grows: u64,
}

/// One mask waiting to reach the device texture.
#[derive(Debug, Clone)]
pub struct PendingUpload {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

impl MaskAtlas {
    /// A fresh atlas at `edge` pixels square.
    pub fn new(edge: u32) -> Self {
        Self {
            packer: matplotlib_gx_core::render::primitives::text::resident::ShelfPacker::new(edge),
            entries: HashMap::new(),
            handles: HashMap::new(),
            next_slot: 0,
            pending_mask_bytes: 0,
            pending_uploads: Vec::new(),
            generation: 1,
            evictions: 0,
            refused: 0,
            grows: 0,
        }
    }

    /// Atlas edge length, in pixels.
    pub fn edge(&self) -> u32 {
        self.packer.size()
    }

    /// Pixels claimed by placed masks.
    pub fn used_pixels(&self) -> u64 {
        self.packer.used_pixels()
    }

    /// Places masks, rasterising any glyph that is not resident yet.
    ///
    /// # Errors
    ///
    /// When the packer cannot place the mask inside the fixed atlas, or the raster
    /// fails. A refusal is counted and returned: silently dropping the glyph would
    /// render a hole and call it a pass.
    pub fn ensure(
        &mut self,
        family: &FamilyKey,
        service: &mut TextService,
    ) -> Result<AtlasEntry, String> {
        if let Some(entry) = self.entries.get(family) {
            // A resident family may have been placed by an earlier call, so its
            // handle is already assigned; `handle_of` is the accessor for it.
            return Ok(*entry);
        }
        let key = RasterKey {
            face: family.raster.face,
            glyph_id: family.raster.glyph_id,
            font_size_bits: family.raster.font_size_bits,
            weight: family.raster.weight,
            x_bucket: family.raster.x_bucket,
            y_bucket: family.raster.y_bucket,
            flags: family.raster.flags,
        };
        let (image, _) = service
            .raster(
                key.face,
                key.glyph_id,
                f32::from_bits(key.font_size_bits),
                key.weight,
                key.x_bucket,
                key.y_bucket,
                cosmic_text::CacheKeyFlags::from_bits_truncate(key.flags),
            )
            .map_err(|error| format!("raster: {error}"))?;
        let width = image.width;
        let height = image.height;
        if width == 0 || height == 0 {
            // A blank glyph has no mask; it is placed with zero extent so callers
            // get a definite answer rather than a silent skip.
            let entry = AtlasEntry {
                placement: matplotlib_gx_core::render::primitives::text::resident::Placement {
                    x: 0,
                    y: 0,
                    width: 0,
                    height: 0,
                },
                left: image.left,
                top: image.top,
                width: 0,
                height: 0,
            };
            self.entries.insert(*family, entry);
            self.assign_handle(family)?;
            return Ok(entry);
        }
        let placement = match self.packer.insert(width, height) {
            Ok(placement) => placement,
            Err(error) => {
                self.refused += 1;
                return Err(format!("atlas placement refused: {error}"));
            }
        };
        let entry = AtlasEntry {
            placement,
            left: image.left,
            top: image.top,
            width,
            height,
        };
        self.entries.insert(*family, entry);
        self.pending_mask_bytes += u64::from(width) * u64::from(height);
        self.pending_uploads.push(PendingUpload {
            x: placement.x,
            y: placement.y,
            width,
            height,
            data: image.data,
        });
        self.assign_handle(family)?;
        Ok(entry)
    }

    /// Give `family` a handle if it has none.
    ///
    /// A family that is resident always has a handle: the indirect arm addresses
    /// its descriptor row through it, so a placed family without one cannot be
    /// drawn.
    fn assign_handle(&mut self, family: &FamilyKey) -> Result<(), String> {
        if self.handles.contains_key(family) {
            return Ok(());
        }
        let slot = self.next_slot;
        if slot >= crate::descriptors::MAX_FAMILY_SLOTS {
            return Err("family slot space exhausted".to_string());
        }
        let handle = FamilyHandle::new(slot, 1).map_err(|error| format!("family handle: {error}"))?;
        self.handles.insert(*family, handle);
        self.next_slot = slot + 1;
        Ok(())
    }

    /// Family handle previously assigned to `family`.
    pub fn handle_of(&self, family: &FamilyKey) -> Option<FamilyHandle> {
        self.handles.get(family).copied()
    }

    /// Mask bytes uploaded since the previous call, then resets the counter.
    pub fn take_mask_bytes_this_frame(&mut self) -> u64 {
        std::mem::take(&mut self.pending_mask_bytes)
    }

    /// Take the pending mask uploads for the device.
    pub fn take_uploads(&mut self) -> Vec<PendingUpload> {
        std::mem::take(&mut self.pending_uploads)
    }

    /// Every resident family and its entry, for the descriptor table.
    pub fn resident(&self) -> impl Iterator<Item = (&FamilyKey, &AtlasEntry)> {
        self.entries.iter()
    }

    /// Number of resident masks.
    pub fn resident_count(&self) -> usize {
        self.entries.len()
    }
}

/// One label uniform as the prototype shaders read it: 48 bytes.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct LabelGpu {
    pub origin: [f32; 2],
    /// `(sin, cos)` of the label rotation; `(0, 1)` for unrotated text.
    ///
    /// Present so the prototype uniform is byte-identical to the product's
    /// `LabelUniformGpu` (48 bytes). Rotation itself is out of this round's
    /// scope, and the shader multiplies by this pair, so an unrotated label is
    /// exactly the identity.
    pub sin_cos: [f32; 2],
    pub color: u32,
    pub visible: u32,
    /// Padding to the 16-byte alignment the shader's `vec4<f32>` clip requires.
    pub _pad: [u32; 2],
    pub clip: [f32; 4],
}

const _: () = assert!(std::mem::size_of::<LabelGpu>() == 48);

impl LabelGpu {
    /// Build one label uniform.
    ///
    /// `baseline_y` is a GX display y; the prototype shaders work in the same
    /// `+Y`-up space as the product resident shader, so no flip happens here.
    pub fn new(
        pen_x: f64,
        baseline_y: f64,
        color: [u8; 4],
        clip: Option<[f64; 4]>,
        target: (u32, u32),
    ) -> Self {
        // An unclipped label needs open bounds. The product encodes them as
        // +/-inf, but a clip reaches the fragment shader through the ordinary
        // interpolators, and interpolating infinities produces NaN
        // (`inf * 0 + (-inf) * 1`), which makes every comparison false and
        // discards the glyph. Finite sentinels far outside any target keep the
        // same meaning without the NaN.
        let clip = clip.unwrap_or([
            -OPEN_BOUND,
            -OPEN_BOUND,
            OPEN_BOUND,
            OPEN_BOUND,
        ]);
        let _ = target;
        Self {
            origin: [pen_x as f32, baseline_y as f32],
            sin_cos: [0.0, 1.0],
            color: u32::from(color[0])
                | (u32::from(color[1]) << 8)
                | (u32::from(color[2]) << 16)
                | (u32::from(color[3]) << 24),
            visible: 1,
            _pad: [0, 0],
            clip: clip.map(|value| value as f32),
        }
    }

    /// Bytes of one uniform.
    pub const BYTES: usize = 48;
}

/// Finite stand-in for an infinite clip bound.
pub const OPEN_BOUND: f64 = 1.0e6;

/// Byte serialisation of a uniform, little-endian.
pub fn label_bytes(label: &LabelGpu) -> [u8; LabelGpu::BYTES] {
    let mut out = [0u8; LabelGpu::BYTES];
    out[0..4].copy_from_slice(&label.origin[0].to_bits().to_le_bytes());
    out[4..8].copy_from_slice(&label.origin[1].to_bits().to_le_bytes());
    out[8..12].copy_from_slice(&label.sin_cos[0].to_bits().to_le_bytes());
    out[12..16].copy_from_slice(&label.sin_cos[1].to_bits().to_le_bytes());
    out[16..20].copy_from_slice(&label.color.to_le_bytes());
    out[20..24].copy_from_slice(&label.visible.to_le_bytes());
    out[24..28].copy_from_slice(&label._pad[0].to_le_bytes());
    out[28..32].copy_from_slice(&label._pad[1].to_le_bytes());
    for (index, value) in label.clip.iter().enumerate() {
        let start = 32 + index * 4;
        out[start..start + 4].copy_from_slice(&value.to_bits().to_le_bytes());
    }
    out
}

/// cosmic's binning, returning the integer part and the bucket.
///
/// This is the same call the product resident path makes (`pen_x + glyph.x`
/// through `SubpixelBin::new`), so the prototype and the product place a bitmap
/// from the same arithmetic.
pub fn bin_of(position: f32) -> (i32, SubpixelBucket) {
    let (integer, bin) = cosmic_text::SubpixelBin::new(position);
    let bucket = match bin {
        cosmic_text::SubpixelBin::Zero => SubpixelBucket::Zero,
        cosmic_text::SubpixelBin::One => SubpixelBucket::Quarter,
        cosmic_text::SubpixelBin::Two => SubpixelBucket::Half,
        cosmic_text::SubpixelBin::Three => SubpixelBucket::ThreeQuarter,
    };
    (integer, bucket)
}

/// The device row a GX height lands on.
///
/// The product snaps the label origin through this rule
/// (`snap_gx_row` in `render/primitives/text/adapt.rs`) so the resident and T3
/// routes share a row instead of one of them keeping a fraction. Reproduced
/// here because the prototypes must start from the same origin the product
/// uses, otherwise a half-row difference shows up as a one-pixel vertical
/// shift on larger sizes.
pub fn snap_gx_row(gx_y: f64, target_height_px: u32) -> f64 {
    let height = f64::from(target_height_px);
    let glyphon_top = height - gx_y;
    height - glyphon_top.round()
}

/// Where the mask atlas texture lives on the device.
pub struct AtlasTexture {
    pub texture: wgpu::Texture,
    pub view: wgpu::TextureView,
    pub sampler: wgpu::Sampler,
    pub edge: u32,
}

impl AtlasTexture {
    /// Create an `R8Unorm` mask atlas.
    pub fn new(device: &wgpu::Device, edge: u32) -> Self {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("prototype mask atlas"),
            size: wgpu::Extent3d {
                width: edge,
                height: edge,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("prototype mask sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            ..Default::default()
        });
        Self {
            texture,
            view,
            sampler,
            edge,
        }
    }

    /// Upload one mask at `(x, y)`.
    pub fn upload(&self, queue: &wgpu::Queue, upload: &PendingUpload) {
        if upload.width == 0 || upload.height == 0 {
            return;
        }
        // `write_texture` requires the row pitch to be a multiple of
        // COPY_BYTES_PER_ROW_ALIGNMENT (256). A 7-pixel-wide mask does not meet
        // that, and passing the raw width made every row read the same
        // bytes -- the glyph rendered as its first mask row repeated for the
        // whole height. The product pads through `texture_row_pitch`; this does
        // the same, repacking into an aligned staging buffer.
        const ALIGNMENT: usize = 256;
        let pitch = (upload.width as usize).div_ceil(ALIGNMENT) * ALIGNMENT;
        let packed;
        let data: &[u8] = if pitch == upload.width as usize {
            &upload.data
        } else {
            let mut buffer = vec![0u8; pitch * upload.height as usize];
            for row in 0..upload.height as usize {
                let source = row * upload.width as usize;
                let destination = row * pitch;
                let end = (source + upload.width as usize).min(upload.data.len());
                if source < end {
                    buffer[destination..destination + (end - source)]
                        .copy_from_slice(&upload.data[source..end]);
                }
            }
            packed = buffer;
            &packed
        };
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.texture,
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: upload.x,
                    y: upload.y,
                    z: 0,
                },
                aspect: wgpu::TextureAspect::All,
            },
            data,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(pitch as u32),
                rows_per_image: Some(upload.height),
            },
            wgpu::Extent3d {
                width: upload.width,
                height: upload.height,
                depth_or_array_layers: 1,
            },
        );
    }
}
