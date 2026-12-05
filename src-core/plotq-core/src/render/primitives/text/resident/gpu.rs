//! Device side of the resident text path: mask texture, buffers, completion.
//!
//! The layers below this module are deliberately device-free so their rules can
//! be tested anywhere. This module is the thin translation into `wgpu`: it owns
//! the R8 coverage texture, the instance storage buffer and the label storage
//! buffer, and it is the only place that knows about queue writes.
//!
//! # Completion, not waiting
//!
//! A frame is submitted, then `Queue::on_submitted_work_done` fires once all work
//! submitted before it has finished. Because one queue orders its submissions,
//! the callback registered after frame `F` proves `F` and every earlier frame are
//! done. The callback only advances a monotonic watermark; the render thread
//! reads it and releases exactly the submissions that are provably complete.
//!
//! Waiting is therefore never the mechanism. A caller that wants a hard barrier
//! can still call [`ResidentGpu::wait_idle`], which is honest about being a wait.
//!
//! # Why the atlas texture may be recreated
//!
//! Growth replaces the texture with a bigger one and re-uploads every mask. The
//! old texture is dropped immediately because a texture bound to an in-flight
//! command buffer stays alive through `wgpu`'s own resource tracking; unlike a
//! buffer range, a whole-texture swap cannot alias a live slot.

use crate::render::core::diagnostics::validation::ValidationScope;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use super::atlas::{AtlasError, ResidentAtlas};
use super::descriptor::{DESCRIPTOR_BYTES, GlyphDescriptor};
use super::encode::{
    GlyphInstance, INSTANCE_BYTES, InstanceArena, LABEL_UNIFORM_BYTES, LabelUniformGpu, ORDER_BYTES,
};
use crate::render::core::memory::upload::FrameUploads;

/// Mask texture format: one coverage byte per pixel.
pub const MASK_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R8Unorm;

/// Usage flags of the mask texture.
const MASK_USAGE: wgpu::TextureUsages =
    wgpu::TextureUsages::COPY_DST.union(wgpu::TextureUsages::TEXTURE_BINDING);

/// Usage flags of the instance buffer.
///
/// The instances are read as a **storage** buffer, not a vertex buffer, because
/// draw order is an indirect table: the shader reads
/// `instances[draw_order[instance_index]]`. `COPY_DST` is what the per-frame
/// upload writes through.
const INSTANCE_USAGE: wgpu::BufferUsages =
    wgpu::BufferUsages::COPY_DST.union(wgpu::BufferUsages::STORAGE);

/// Usage flags of the draw-order index buffer.
const ORDER_USAGE: wgpu::BufferUsages =
    wgpu::BufferUsages::COPY_DST.union(wgpu::BufferUsages::STORAGE);
/// Usage flags of the label buffer, which the vertex stage reads as storage.
const LABEL_USAGE: wgpu::BufferUsages =
    wgpu::BufferUsages::COPY_DST.union(wgpu::BufferUsages::STORAGE);

/// Failure of a device-side operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GpuError {
    /// The atlas refused the request; the cause is reported by the atlas.
    Atlas(AtlasError),
    /// A buffer or texture could not be created at the requested size.
    SizeUnsupported {
        /// Requested width.
        width: u32,
        /// Requested height.
        height: u32,
        /// Device limit.
        limit: u32,
    },
    /// Descriptor storage or upload preparation failed.
    Descriptor {
        /// Specific cause, preserved for diagnosis.
        message: String,
    },
    /// A staged upload was rejected; the original cause is preserved.
    Upload {
        /// Upload rejection including its limit and reason.
        message: String,
    },
    /// The shader or pipeline failed validation.
    Pipeline {
        /// Driver message, kept verbatim for the log.
        message: String,
    },
}

impl std::fmt::Display for GpuError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Atlas(error) => write!(f, "{error}"),
            Self::SizeUnsupported {
                width,
                height,
                limit,
            } => write!(f, "{width}x{height} exceeds the device limit {limit}"),
            Self::Upload { message } => write!(f, "resident upload rejected: {message}"),
            Self::Descriptor { message } => write!(f, "resident descriptors: {message}"),
            Self::Pipeline { message } => write!(f, "resident text pipeline failed: {message}"),
        }
    }
}

impl std::error::Error for GpuError {}

impl From<AtlasError> for GpuError {
    fn from(error: AtlasError) -> Self {
        Self::Atlas(error)
    }
}

/// One mask ready to be uploaded.
#[derive(Debug, Clone, Copy)]
pub struct MaskUpload<'a> {
    /// Destination in the atlas texture, in pixels.
    pub placement: super::pack::Placement,
    /// Coverage bytes, `width * height`, one byte per pixel.
    pub bytes: &'a [u8],
}

/// Device resources of one resident text overlay.
pub struct ResidentGpu {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    size: u32,
    instance_buffer: wgpu::Buffer,
    label_buffer: wgpu::Buffer,
    order_buffer: wgpu::Buffer,
    descriptor_buffer: wgpu::Buffer,
    completed_submission: Arc<AtomicU64>,
    /// Reused serialization storage, bounded by the resource slice being uploaded.
    byte_scratch: Vec<u8>,
}

impl std::fmt::Debug for ResidentGpu {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ResidentGpu")
            .field("size", &self.size)
            .field("instance_capacity", &self.instance_capacity())
            .field(
                "completed_submission",
                &self.completed_submission.load(Ordering::Acquire),
            )
            .finish_non_exhaustive()
    }
}

impl ResidentGpu {
    /// Create the device resources for an atlas of `size` pixels and
    /// `instance_capacity` glyph instances.
    ///
    /// # Errors
    ///
    /// [`GpuError::SizeUnsupported`] when the atlas or the instance count needs
    /// more GPU memory than the device advertises.
    pub fn new(
        device: &wgpu::Device,
        size: u32,
        instance_capacity: usize,
        label_capacity: usize,
    ) -> Result<Self, GpuError> {
        let limit = device.limits().max_texture_dimension_2d;
        if size == 0 || size > limit {
            return Err(GpuError::SizeUnsupported {
                width: size,
                height: size,
                limit,
            });
        }
        let (texture, view) = create_mask_texture(device, size);
        let instance_buffer = create_buffer(
            device,
            "PlotQ resident text instances",
            (instance_capacity * std::mem::size_of::<GlyphInstance>()) as u64,
            INSTANCE_USAGE,
        );
        let label_buffer = create_buffer(
            device,
            "PlotQ resident text labels",
            (label_capacity * LABEL_UNIFORM_BYTES) as u64,
            LABEL_USAGE,
        );
        let order_buffer = create_buffer(
            device,
            "PlotQ resident text draw order",
            (instance_capacity * super::encode::ORDER_BYTES) as u64,
            ORDER_USAGE,
        );
        Ok(Self {
            texture,
            view,
            size,
            instance_buffer,
            label_buffer,
            order_buffer,
            descriptor_buffer: create_buffer(
                device,
                "PlotQ glyph variants",
                (instance_capacity.clamp(1, 65535) * 4 * DESCRIPTOR_BYTES) as u64,
                INSTANCE_USAGE,
            ),
            completed_submission: Arc::new(AtomicU64::new(0)),
            byte_scratch: Vec::new(),
        })
    }

    /// Atlas edge length of the current texture.
    pub fn size(&self) -> u32 {
        self.size
    }

    /// Mask texture view for the bind group.
    pub fn view(&self) -> &wgpu::TextureView {
        &self.view
    }

    /// Instance storage buffer.
    pub fn instance_buffer(&self) -> &wgpu::Buffer {
        &self.instance_buffer
    }

    /// Label storage buffer.
    pub fn label_buffer(&self) -> &wgpu::Buffer {
        &self.label_buffer
    }

    /// Draw-order index buffer.
    pub fn order_buffer(&self) -> &wgpu::Buffer {
        &self.order_buffer
    }

    /// Instance capacity in glyphs.
    pub fn instance_capacity(&self) -> usize {
        (self.instance_buffer.size() / std::mem::size_of::<GlyphInstance>() as u64) as usize
    }

    /// Label capacity.
    pub fn label_capacity(&self) -> usize {
        (self.label_buffer.size() / LABEL_UNIFORM_BYTES as u64) as usize
    }

    pub(crate) fn descriptor_buffer(&self) -> &wgpu::Buffer {
        &self.descriptor_buffer
    }

    pub(crate) fn upload_descriptors(
        &mut self,
        queue: &wgpu::Queue,
        uploads: &mut FrameUploads,
        rows: &[GlyphDescriptor],
        start: usize,
        end: usize,
    ) -> Result<(), GpuError> {
        if end > rows.len()
            || start > end
            || end * DESCRIPTOR_BYTES > self.descriptor_buffer.size() as usize
        {
            return Err(GpuError::Descriptor {
                message: "descriptor range exceeds buffer".into(),
            });
        }
        self.byte_scratch.clear();
        for row in &rows[start..end] {
            row.bytes(&mut self.byte_scratch);
        }
        uploads.write(
            queue,
            &self.descriptor_buffer,
            (start * DESCRIPTOR_BYTES) as u64,
            &self.byte_scratch,
        );
        Ok(())
    }

    /// Upload one mask into the atlas texture.
    ///
    /// # Errors
    ///
    /// [`GpuError::SizeUnsupported`] when the mask would run past the texture.
    pub(crate) fn upload_mask(
        &self,
        queue: &wgpu::Queue,
        uploads: &mut FrameUploads,
        upload: MaskUpload<'_>,
    ) -> Result<(), GpuError> {
        let placement = upload.placement;
        let expected = (placement.width as usize) * (placement.height as usize);
        if upload.bytes.len() < expected {
            return Err(GpuError::SizeUnsupported {
                width: placement.width,
                height: placement.height,
                limit: self.size,
            });
        }
        if placement.x + placement.width > self.size || placement.y + placement.height > self.size {
            return Err(GpuError::SizeUnsupported {
                width: placement.x + placement.width,
                height: placement.y + placement.height,
                limit: self.size,
            });
        }
        uploads
            .write_texture_region(
                queue,
                &self.texture,
                wgpu::Origin3d {
                    x: placement.x,
                    y: placement.y,
                    z: 0,
                },
                wgpu::Extent3d {
                    width: placement.width,
                    height: placement.height,
                    depth_or_array_layers: 1,
                },
                &upload.bytes[..expected],
                1,
            )
            .map_err(|error| GpuError::Upload {
                message: format!("{error:?}"),
            })
    }

    /// Upload one contiguous instance range.
    ///
    /// # Errors
    ///
    /// [`GpuError::SizeUnsupported`] when the range runs past the buffer.
    pub(crate) fn upload_instances(
        &mut self,
        queue: &wgpu::Queue,
        uploads: &mut FrameUploads,
        arena: &InstanceArena,
        start: usize,
        end: usize,
    ) -> Result<(), GpuError> {
        let stride = std::mem::size_of::<GlyphInstance>();
        let capacity = self.instance_capacity();
        if end > capacity || start > end {
            return Err(GpuError::SizeUnsupported {
                width: end as u32,
                height: capacity as u32,
                limit: capacity as u32,
            });
        }
        if start == end {
            return Ok(());
        }
        write_instance_bytes(&mut self.byte_scratch, &arena.data()[start..end]);
        uploads.write(
            queue,
            &self.instance_buffer,
            (start * stride) as u64,
            &self.byte_scratch,
        );
        Ok(())
    }

    /// Upload one contiguous label-uniform range.
    ///
    /// # Errors
    ///
    /// [`GpuError::SizeUnsupported`] when the range runs past the buffer.
    pub(crate) fn upload_labels(
        &mut self,
        queue: &wgpu::Queue,
        uploads: &mut FrameUploads,
        labels: &[LabelUniformGpu],
        start: usize,
        end: usize,
    ) -> Result<(), GpuError> {
        let capacity = self.label_capacity();
        if end > capacity || end > labels.len() || start > end {
            return Err(GpuError::SizeUnsupported {
                width: end as u32,
                height: capacity as u32,
                limit: capacity as u32,
            });
        }
        if start == end {
            return Ok(());
        }
        write_label_bytes(&mut self.byte_scratch, &labels[start..end]);
        uploads.write(
            queue,
            &self.label_buffer,
            (start * LABEL_UNIFORM_BYTES) as u64,
            &self.byte_scratch,
        );
        Ok(())
    }

    /// Upload one contiguous draw-order range.
    ///
    /// # Errors
    ///
    /// [`GpuError::SizeUnsupported`] when the range runs past the buffer.
    pub(crate) fn upload_order(
        &mut self,
        queue: &wgpu::Queue,
        uploads: &mut FrameUploads,
        indices: &[u32],
        start: usize,
        end: usize,
    ) -> Result<(), GpuError> {
        let capacity = (self.order_buffer.size() / super::encode::ORDER_BYTES as u64) as usize;
        if end > capacity || end > indices.len() || start > end {
            return Err(GpuError::SizeUnsupported {
                width: end as u32,
                height: capacity as u32,
                limit: capacity as u32,
            });
        }
        if start == end {
            return Ok(());
        }
        let bytes = &mut self.byte_scratch;
        bytes.clear();
        for index in &indices[start..end] {
            bytes.extend_from_slice(&index.to_ne_bytes());
        }
        uploads.write(
            queue,
            &self.order_buffer,
            (start * super::encode::ORDER_BYTES) as u64,
            bytes,
        );
        Ok(())
    }

    /// Register the completion callback for the submission that just carried
    /// `submission_id`.
    ///
    /// The callback only advances a watermark. It never touches the atlas: the
    /// render thread does that after reading the watermark, so no mutable state
    /// is shared with the driver thread.
    pub fn after_submit(&self, queue: &wgpu::Queue, submission_id: u64) {
        let completed = Arc::clone(&self.completed_submission);
        queue.on_submitted_work_done(move || {
            completed.fetch_max(submission_id, Ordering::AcqRel);
        });
    }

    /// Highest submission id the GPU has provably finished.
    pub fn completed_submission(&self) -> u64 {
        self.completed_submission.load(Ordering::Acquire)
    }

    /// Release every submission the GPU has provably finished.
    ///
    /// This is the recycling step. It is O(outstanding) and normally releases all
    /// of them, because a callback for id `N` proves every id `<= N` is done.
    pub fn recycle(&self, atlas: &mut ResidentAtlas) -> usize {
        let done = self.completed_submission();
        if done == 0 {
            return 0;
        }
        let before = atlas.in_flight_ids().len();
        for id in atlas.in_flight_ids() {
            if id <= done {
                atlas.complete(id);
            }
        }
        before - atlas.in_flight_ids().len()
    }

    /// Replace the mask texture with one of `new_size` pixels.
    ///
    /// Returns the old texture's edge length. The caller must re-place and
    /// re-upload every resident mask afterwards, which is what
    /// [`ResidentAtlas::grow`] computes.
    ///
    /// # Errors
    ///
    /// [`GpuError::SizeUnsupported`] when `new_size` exceeds the device limit.
    pub fn resize_texture(
        &mut self,
        device: &wgpu::Device,
        new_size: u32,
    ) -> Result<u32, GpuError> {
        let limit = device.limits().max_texture_dimension_2d;
        if new_size == 0 || new_size > limit {
            return Err(GpuError::SizeUnsupported {
                width: new_size,
                height: new_size,
                limit,
            });
        }
        let old = self.size;
        let (texture, view) = create_mask_texture(device, new_size);
        self.texture = texture;
        self.view = view;
        self.size = new_size;
        Ok(old)
    }

    /// Wait for the queue to go idle.
    ///
    /// This is a real barrier and is meant for shutdown, readback and the
    /// benchmark's completion endpoint. A normal frame must not call it: that
    /// would turn the asynchronous path back into a per-frame wait.
    pub fn wait_idle(&self, device: &wgpu::Device) {
        // A bare Wait needs a submission index to bound it; `None` means "wait
        // for whatever is pending", which is exactly a shutdown barrier.
        device
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: None,
            })
            .ok();
    }
}

fn create_mask_texture(device: &wgpu::Device, size: u32) -> (wgpu::Texture, wgpu::TextureView) {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("PlotQ resident text mask atlas"),
        size: wgpu::Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: MASK_FORMAT,
        usage: MASK_USAGE,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    (texture, view)
}

fn create_buffer(
    device: &wgpu::Device,
    label: &str,
    bytes: u64,
    usage: wgpu::BufferUsages,
) -> wgpu::Buffer {
    // A zero-sized binding is invalid, so an empty request gets one element of
    // room. `instance_capacity` then reports at least that element.
    let bytes = bytes.max(16);
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: bytes,
        usage,
        mapped_at_creation: false,
    })
}

/// Cast instances to bytes without pulling in a derive on the GPU struct.
fn write_instance_bytes(out: &mut Vec<u8>, instances: &[GlyphInstance]) {
    out.clear();
    out.reserve(instances.len() * INSTANCE_BYTES);
    for instance in instances {
        for value in instance.local {
            out.extend_from_slice(&value.to_ne_bytes());
        }
        out.extend_from_slice(&instance.descriptor.to_ne_bytes());
        out.extend_from_slice(&instance.label.to_ne_bytes());
    }
}

#[cfg(test)]
fn instance_bytes(instances: &[GlyphInstance]) -> Vec<u8> {
    let mut out = Vec::new();
    write_instance_bytes(&mut out, instances);
    out
}

/// Cast label uniforms to bytes.
fn write_label_bytes(out: &mut Vec<u8>, labels: &[LabelUniformGpu]) {
    out.clear();
    out.reserve(labels.len() * LABEL_UNIFORM_BYTES);
    for label in labels {
        out.extend_from_slice(&label.origin[0].to_ne_bytes());
        out.extend_from_slice(&label.origin[1].to_ne_bytes());
        out.extend_from_slice(&label.sin_cos[0].to_ne_bytes());
        out.extend_from_slice(&label.sin_cos[1].to_ne_bytes());
        out.extend_from_slice(&label.color.to_ne_bytes());
        out.extend_from_slice(&label.visible.to_ne_bytes());
        out.extend_from_slice(&label._pad0.to_ne_bytes());
        out.extend_from_slice(&label._pad1.to_ne_bytes());
        out.extend_from_slice(&label.clip[0].to_ne_bytes());
        out.extend_from_slice(&label.clip[1].to_ne_bytes());
        out.extend_from_slice(&label.clip[2].to_ne_bytes());
        out.extend_from_slice(&label.clip[3].to_ne_bytes());
    }
}

#[cfg(test)]
fn label_bytes(labels: &[LabelUniformGpu]) -> Vec<u8> {
    let mut out = Vec::new();
    write_label_bytes(&mut out, labels);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instance_bytes_match_the_declared_stride() {
        let instances = [
            GlyphInstance::new([1.0, 2.0], 3, 7),
            GlyphInstance::new([8.0, 9.0], 10, 14),
        ];
        let bytes = instance_bytes(&instances);
        assert_eq!(bytes.len(), 2 * std::mem::size_of::<GlyphInstance>());
        assert_eq!(bytes.len(), 2 * super::super::encode::INSTANCE_BYTES);

        let read_f32 =
            |offset| f32::from_ne_bytes(bytes[offset..offset + 4].try_into().expect("f32"));
        let read_u32 =
            |offset| u32::from_ne_bytes(bytes[offset..offset + 4].try_into().expect("u32"));
        assert_eq!(read_f32(0), 1.0);
        assert_eq!(read_f32(4), 2.0);
        assert_eq!(read_u32(8), 3);
        assert_eq!(read_u32(12), 7);
        assert_eq!(read_f32(16), 8.0);
        assert_eq!(read_u32(24), 10);
        assert_eq!(read_u32(28), 14);
    }

    #[test]
    fn label_bytes_match_the_declared_stride() {
        let labels = [LabelUniformGpu {
            origin: [10.0, 20.0],
            sin_cos: [0.0, 1.0],
            color: 0x1020_3040,
            visible: 1,
            _pad0: 0,
            _pad1: 0,
            clip: [1.0, 2.0, 3.0, 4.0],
        }];
        let bytes = label_bytes(&labels);
        assert_eq!(bytes.len(), LABEL_UNIFORM_BYTES);
        let read_f32 = |offset: usize| {
            f32::from_ne_bytes(bytes[offset..offset + 4].try_into().expect("4 bytes"))
        };
        assert_eq!(read_f32(0), 10.0);
        assert_eq!(read_f32(4), 20.0);
        assert_eq!(read_f32(8), 0.0);
        assert_eq!(read_f32(12), 1.0);
        assert_eq!(read_f32(32), 1.0);
        assert_eq!(read_f32(44), 4.0);
    }

    #[test]
    fn mask_format_is_single_channel_coverage() {
        assert_eq!(MASK_FORMAT, wgpu::TextureFormat::R8Unorm);
        assert_eq!(MASK_FORMAT.block_copy_size(None), Some(1));
    }
}

// ── Pipeline ─────────────────────────────────────────────────────────────

/// Vertex layout attributes of the instance struct, kept for the ABI contract.
///
/// The instances are bound as a **storage** buffer, so the pipeline declares no
/// vertex buffer. These entries still describe the field order the shader
/// indexes, and the ABI test asserts them against the WGSL struct.
pub const INSTANCE_ATTRIBUTES: [wgpu::VertexAttribute; 3] = [
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Float32x2,
        offset: 0,
        shader_location: 0,
    },
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Uint32,
        offset: 8,
        shader_location: 1,
    },
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Uint32,
        offset: 12,
        shader_location: 2,
    },
];

/// Bind-group layout of the mask atlas and its sampler.
pub fn mask_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("PlotQ resident text mask layout"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                // The vertex stage calls `textureDimensions` to turn atlas pixels
                // into UVs, so the mask must be visible to both stages.
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::NonFiltering),
                count: None,
            },
        ],
    })
}

/// Bind-group layout of the instance storage buffer and its draw order.
///
/// They share one group because the device advertises four bind groups and
/// group 3 is the last available: binding 0 is the instance array, binding 1 the
/// indirect index table.
pub fn instance_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("PlotQ resident text instance layout"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: wgpu::BufferSize::new(INSTANCE_BYTES as u64),
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: wgpu::BufferSize::new(ORDER_BYTES as u64),
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: wgpu::BufferSize::new(DESCRIPTOR_BYTES as u64),
                },
                count: None,
            },
        ],
    })
}

/// Bind-group layout of the label storage buffer.
pub fn label_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("PlotQ resident text label layout"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only: true },
                has_dynamic_offset: false,
                min_binding_size: wgpu::BufferSize::new(LABEL_UNIFORM_BYTES as u64),
            },
            count: None,
        }],
    })
}

/// Bind-group layout of the target-size uniform.
pub fn params_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("PlotQ resident text params layout"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: wgpu::BufferSize::new(16),
            },
            count: None,
        }],
    })
}

/// A prepared frame's bind groups and draw parameters.
///
/// Built once per prepare and reused by every pass that draws the overlay. The
/// bind groups borrow the resources they point at, so a caller cannot keep them
/// across a texture resize; rebuilding them is one descriptor, not a pass.
#[derive(Clone)]
pub struct OverlayBindings {
    mask: wgpu::BindGroup,
    labels: wgpu::BindGroup,
    params: wgpu::BindGroup,
    instances: wgpu::BindGroup,
    params_buffer: wgpu::Buffer,
    instance_count: u32,
}

impl std::fmt::Debug for OverlayBindings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OverlayBindings")
            .field("instance_count", &self.instance_count)
            .finish_non_exhaustive()
    }
}

impl OverlayBindings {
    /// Build the four bind groups for one frame.
    ///
    /// `instance_count` is the **draw** count: the number of entries in the
    /// order table, not the arena's address high-water mark. `target_size` is
    /// written into the params uniform so the vertex stage can map PlotQ pixels to
    /// clip space.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        mask_view: &wgpu::TextureView,
        sampler: &wgpu::Sampler,
        label_buffer: &wgpu::Buffer,
        instance_buffer: &wgpu::Buffer,
        order_buffer: &wgpu::Buffer,
        descriptor_buffer: &wgpu::Buffer,
        mask_layout: &wgpu::BindGroupLayout,
        label_layout: &wgpu::BindGroupLayout,
        params_layout: &wgpu::BindGroupLayout,
        target_size: [f32; 2],
        instance_count: u32,
        params_buffer: &wgpu::Buffer,
        params_cache: &mut [f32; 2],
    ) -> Self {
        let instances = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("PlotQ resident text instances"),
            layout: &instance_layout(device),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: instance_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: order_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: descriptor_buffer.as_entire_binding(),
                },
            ],
        });
        // Reuse the overlay's persistent params buffer: creating and writing one
        // per frame is a device allocation in the hot path, and the target size
        // only changes on a resize.
        let params_buffer = params_buffer.clone();
        Self::update_params(queue, &params_buffer, params_cache, target_size);

        let mask = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("PlotQ resident text mask"),
            layout: mask_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(mask_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
            ],
        });
        let labels = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("PlotQ resident text labels"),
            layout: label_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: label_buffer.as_entire_binding(),
            }],
        });
        let params = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("PlotQ resident text params"),
            layout: params_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: params_buffer.as_entire_binding(),
            }],
        });
        Self {
            mask,
            labels,
            params,
            instances,
            params_buffer,
            instance_count,
        }
    }

    pub(super) fn update_params(
        queue: &wgpu::Queue,
        params_buffer: &wgpu::Buffer,
        params_cache: &mut [f32; 2],
        target_size: [f32; 2],
    ) {
        if *params_cache != target_size {
            let mut bytes = Vec::with_capacity(16);
            bytes.extend_from_slice(&target_size[0].to_ne_bytes());
            bytes.extend_from_slice(&target_size[1].to_ne_bytes());
            bytes.extend_from_slice(&0.0f32.to_ne_bytes());
            bytes.extend_from_slice(&0.0f32.to_ne_bytes());
            queue.write_buffer(params_buffer, 0, &bytes);
            *params_cache = target_size;
        }
    }

    pub(super) fn with_instance_count(mut self, instance_count: u32) -> Self {
        self.instance_count = instance_count;
        self
    }

    /// Bind the pipeline and its four groups and issue one draw.
    ///
    /// Four vertices per instance (a triangle strip), one instance per order
    /// entry. Instance `i` reads `instances[order[i]]`, so this call's instance
    /// count is the draw order's length.
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>, pipeline: &wgpu::RenderPipeline) {
        self.draw_range(pass, pipeline, 0..self.instance_count);
    }

    /// Draw a prevalidated interval of the current indirect painter table.
    pub(super) fn draw_range(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        pipeline: &wgpu::RenderPipeline,
        range: std::ops::Range<u32>,
    ) {
        if range.is_empty() {
            return;
        }
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &self.mask, &[]);
        pass.set_bind_group(1, &self.labels, &[]);
        pass.set_bind_group(2, &self.params, &[]);
        pass.set_bind_group(3, &self.instances, &[]);
        pass.draw(0..4, range);
    }

    /// Instances this draw covers.
    pub fn instance_count(&self) -> u32 {
        self.instance_count
    }

    /// Params buffer, kept so the caller can rewrite the target size on resize.
    pub fn params_buffer(&self) -> &wgpu::Buffer {
        &self.params_buffer
    }
}

/// Sampler for the mask atlas: nearest, clamped. Glyph masks must not be
/// filtered, or a 1:1 bitmap would blur at the edges.
pub fn mask_sampler(device: &wgpu::Device) -> wgpu::Sampler {
    device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("PlotQ resident text mask sampler"),
        address_mode_u: wgpu::AddressMode::ClampToEdge,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        address_mode_w: wgpu::AddressMode::ClampToEdge,
        mag_filter: wgpu::FilterMode::Nearest,
        min_filter: wgpu::FilterMode::Nearest,
        mipmap_filter: wgpu::MipmapFilterMode::Nearest,
        ..Default::default()
    })
}

/// Create the resident text pipeline for `format`.
///
/// Blend is the product's straight Source-over contract: the fragment writes
/// `rgb` plus `a * mask`, and the hardware premultiplies on write, which is what
/// the stroke pass produces. The colour arrives sRGB-encoded and is never
/// decoded, matching [`crate::render::core::target::text_blend`].
///
/// # Errors
///
/// [`GpuError::SizeUnsupported`] when the shader or pipeline fails validation.
pub fn create_pipeline(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
) -> Result<wgpu::RenderPipeline, GpuError> {
    create_pipeline_sampled(device, format, 1)
}

/// Internal Figure variant; legacy overlay passes remain single sampled.
pub(crate) fn create_pipeline_sampled(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    sample_count: u32,
) -> Result<wgpu::RenderPipeline, GpuError> {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("PlotQ resident text shader"),
        source: wgpu::ShaderSource::Wgsl(include_str!("resident.wgsl").into()),
    });
    let mask = mask_layout(device);
    let label = label_layout(device);
    let params = params_layout(device);
    let instances = instance_layout(device);
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("PlotQ resident text pipeline layout"),
        bind_group_layouts: &[Some(&mask), Some(&label), Some(&params), Some(&instances)],
        immediate_size: 0,
    });
    let scope = ValidationScope::new(&device);
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("PlotQ resident text"),
        layout: Some(&pipeline_layout),
        // No vertex buffer: instances and their order are storage bindings.
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleStrip,
            strip_index_format: None,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState {
            count: sample_count,
            ..Default::default()
        },
        multiview_mask: None,
        cache: None,
    });
    if let Some(error) = scope.finish() {
        return Err(GpuError::Pipeline {
            message: error.to_string(),
        });
    }
    Ok(pipeline)
}
