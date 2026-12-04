//! Resident GPU resources for one marker Collection: the instance buffer, the
//! bind group, the mesh buffer for the M0 arm, and the revision bookkeeping
//! that decides what a frame uploads.
//!
//! # Ownership
//!
//! One [`InstanceResources`] per Collection. Buffers grow by doubling and are
//! never shrunk, so a steady-state frame allocates nothing. The bind group is
//! rebuilt only when a buffer object is replaced.
//!
//! # Revisions
//!
//! | revision | changes when | a change forces |
//! |---|---|---|
//! | `position` | a point moved, or the view moved | position stream upload |
//! | `size` | a per-point size changed | size stream upload |
//! | `color` | a per-point colour changed | colour stream upload |
//! | `rank` | the painter order moved | rank stream upload |
//! | `shape` | a shape or the point count changed | full descriptor upload |
//!
//! A uniform-style Collection keeps its colour and edge in the 64-byte uniform
//! block, so a style-only frame rewrites the uniform and uploads no instance
//! byte. A view-only frame rewrites the uniform and uploads no instance byte,
//! which is the contract's zero-point-upload requirement.

use super::pipeline::{INSTANCE_STRIDE_BYTES, MarkerUniform, UNIFORM_STRIDE_BYTES};
use super::request::{MarkerError, ReadPath};
use super::shape::MeshTemplate;

/// Smallest buffer the resources allocate.
const MIN_BUFFER_BYTES: u64 = 4096;

/// Revisions that decide a frame's GPU work.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Revisions {
    /// Point positions.
    pub position: u64,
    /// Per-point sizes.
    pub size: u64,
    /// Per-point colours.
    pub color: u64,
    /// Painter ranks.
    pub rank: u64,
    /// Shapes and point count.
    pub shape: u64,
    /// Camera. A camera change moves every display position, so it invalidates
    /// the packed instance stream even when the data-space points are unchanged.
    pub view: u64,
}

/// Counters from one prepare call.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PrepareStats {
    /// Instance bytes written this call.
    pub instance_upload_bytes: u64,
    /// Uniform bytes written this call.
    pub uniform_upload_bytes: u64,
    /// `Queue::write_buffer` calls issued this call.
    pub upload_calls: u64,
    /// Buffers created this call.
    pub buffer_creations: u32,
    /// Bind groups created this call.
    pub bind_group_creations: u32,
    /// Points whose position was visited this call.
    pub points_scanned: u64,
    /// Points whose bytes were packed this call.
    pub points_packed: u64,
}

/// One resident marker Collection.
pub struct InstanceResources {
    instance_buffer: Option<wgpu::Buffer>,
    mesh_buffer: Option<wgpu::Buffer>,
    index_buffer: Option<wgpu::Buffer>,
    bind_group: Option<wgpu::BindGroup>,
    instance_capacity: u64,
    mesh_capacity: u64,
    index_capacity: u64,
    resident: Option<Revisions>,
    resident_count: usize,
    resident_uniform: Option<MarkerUniform>,
    buffer_generation: u64,
    read_path: ReadPath,
}

impl InstanceResources {
    /// Empty resources for one read path.
    pub fn new(read_path: ReadPath) -> Self {
        Self {
            instance_buffer: None,
            mesh_buffer: None,
            index_buffer: None,
            bind_group: None,
            instance_capacity: 0,
            mesh_capacity: 0,
            index_capacity: 0,
            resident: None,
            resident_count: 0,
            resident_uniform: None,
            buffer_generation: 0,
            read_path,
        }
    }

    /// The read path these resources serve.
    pub fn read_path(&self) -> ReadPath {
        self.read_path
    }

    /// Resident point count.
    pub fn resident_count(&self) -> usize {
        self.resident_count
    }

    /// Allocated instance bytes.
    pub fn instance_capacity(&self) -> u64 {
        self.instance_capacity
    }

    /// Instance buffer, once one exists.
    pub fn instance_buffer(&self) -> Option<&wgpu::Buffer> {
        self.instance_buffer.as_ref()
    }

    /// Mesh buffer, once one exists.
    pub fn mesh_buffer(&self) -> Option<&wgpu::Buffer> {
        self.mesh_buffer.as_ref()
    }

    /// Bind group, once one exists.
    pub fn bind_group(&self) -> Option<&wgpu::BindGroup> {
        self.bind_group.as_ref()
    }

    /// Index buffer the M0 arm draws with.
    ///
    /// The M0 arm draws one indexed triangle list per shape run, so it needs an
    /// index buffer. The mesh buffer holds the shape vertices and the index
    /// buffer holds the shape's triangle indices; both are uploaded by
    /// [`Self::prepare_mesh`].
    pub fn mesh_index_buffer(&self) -> Option<&wgpu::Buffer> {
        self.index_buffer.as_ref()
    }

    /// Drop every buffer and bind group.
    pub fn clear(&mut self) {
        self.instance_buffer = None;
        self.mesh_buffer = None;
        self.index_buffer = None;
        self.bind_group = None;
        self.instance_capacity = 0;
        self.mesh_capacity = 0;
        self.index_capacity = 0;
        self.resident = None;
        self.resident_count = 0;
        self.resident_uniform = None;
        self.buffer_generation = self.buffer_generation.wrapping_add(1);
    }

    /// Whether the resident instance list matches these revisions.
    pub fn is_current(&self, revisions: Revisions) -> bool {
        self.resident == Some(revisions)
    }

    /// Whether the resident uniform matches these values.
    pub fn uniform_current(&self, uniform: &MarkerUniform) -> bool {
        self.resident_uniform == Some(*uniform)
    }

    /// Prepare one Collection for drawing.
    ///
    /// `descriptors` is the packed 64-byte record list; it is uploaded only when
    /// a revision changed. `uniform` is written only when its value changed, so
    /// a static frame performs no upload at all and a view-only frame writes 64
    /// bytes.
    ///
    /// # Errors
    ///
    /// [`MarkerError::LimitExceeded`] when a buffer would exceed the device's
    /// storage binding limit.
    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        layout: &wgpu::BindGroupLayout,
        uniform_buffer: &wgpu::Buffer,
        uniform_offset: u64,
        uniform: &MarkerUniform,
        descriptors: &[u8],
        revisions: Revisions,
        count: usize,
    ) -> Result<PrepareStats, MarkerError> {
        let mut stats = PrepareStats::default();
        let limit = storage_buffer_limit(device);
        let bytes = descriptors.len() as u64;
        if bytes > limit {
            return Err(MarkerError::LimitExceeded {
                resource: "marker instance bytes",
                required: bytes,
                limit,
            });
        }
        let mut rebuilt = false;
        if self.instance_capacity < bytes {
            self.instance_capacity = grow(bytes);
            let usage = match self.read_path {
                ReadPath::VertexBuffer => {
                    wgpu::BufferUsages::VERTEX
                        | wgpu::BufferUsages::STORAGE
                        | wgpu::BufferUsages::COPY_DST
                }
                ReadPath::StoragePulling => {
                    wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST
                }
            };
            self.instance_buffer = Some(device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("PlotQ marker instances"),
                size: self.instance_capacity,
                usage,
                mapped_at_creation: false,
            }));
            self.buffer_generation = self.buffer_generation.wrapping_add(1);
            stats.buffer_creations += 1;
            self.resident = None;
            rebuilt = true;
        }
        // An empty descriptor list means the caller kept the instance buffer
        // resident and only re-prepared the uniform, so there is nothing to
        // upload and the residency ledger must not be rewritten.
        if !descriptors.is_empty() && self.resident != Some(revisions) {
            if let Some(buffer) = self.instance_buffer.as_ref() {
                queue.write_buffer(buffer, 0, descriptors);
                stats.upload_calls += 1;
                stats.instance_upload_bytes = bytes;
            }
            self.resident = Some(revisions);
            self.resident_count = count;
            stats.points_packed = count as u64;
        }
        if !self.uniform_current(uniform) {
            queue.write_buffer(uniform_buffer, uniform_offset, &uniform.to_bytes());
            stats.upload_calls += 1;
            stats.uniform_upload_bytes = UNIFORM_STRIDE_BYTES;
            self.resident_uniform = Some(*uniform);
        }
        if rebuilt || self.bind_group.is_none() {
            let instances = self
                .instance_buffer
                .as_ref()
                .ok_or(MarkerError::AllocationFailed)?;
            let mut entries = vec![
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: uniform_buffer,
                        offset: uniform_offset,
                        size: std::num::NonZeroU64::new(UNIFORM_STRIDE_BYTES),
                    }),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: instances.as_entire_binding(),
                },
            ];
            entries.push(wgpu::BindGroupEntry {
                binding: 2,
                resource: match self.mesh_buffer.as_ref() {
                    Some(mesh) => mesh.as_entire_binding(),
                    None => instances.as_entire_binding(),
                },
            });
            self.bind_group = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("PlotQ marker bind group"),
                layout,
                entries: &entries,
            }));
            stats.bind_group_creations += 1;
        }
        Ok(stats)
    }

    /// Upload the M0 mesh for one shape: vertices and triangle indices.
    ///
    /// The mesh is a unit-shape triangle list, so the buffer contents do not
    /// depend on the marker size; only the frozen circle's segment count does,
    /// and that is fixed by the template the caller built.
    ///
    /// # Errors
    ///
    /// [`MarkerError::LimitExceeded`] when a buffer would exceed the device
    /// limit.
    pub fn prepare_mesh(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        template: &MeshTemplate,
    ) -> Result<PrepareStats, MarkerError> {
        let mut stats = PrepareStats::default();
        let vertex_bytes = (template.vertices.len() as u64) * 8;
        let index_bytes = (template.indices.len() as u64) * 4;
        let limit = storage_buffer_limit(device);
        for (name, required) in [
            ("marker mesh vertex bytes", vertex_bytes),
            ("marker mesh index bytes", index_bytes),
        ] {
            if required > limit {
                return Err(MarkerError::LimitExceeded {
                    resource: name,
                    required,
                    limit,
                });
            }
        }
        let mut rebuilt = false;
        if self.mesh_capacity < vertex_bytes {
            self.mesh_capacity = grow(vertex_bytes);
            self.mesh_buffer = Some(device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("PlotQ marker mesh vertices"),
                size: self.mesh_capacity,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
            stats.buffer_creations += 1;
            rebuilt = true;
        }
        if self.index_capacity < index_bytes {
            self.index_capacity = grow(index_bytes);
            self.index_buffer = Some(device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("PlotQ marker mesh indices"),
                size: self.index_capacity,
                usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
            stats.buffer_creations += 1;
            rebuilt = true;
        }
        let mut vertices = Vec::with_capacity(vertex_bytes as usize);
        for vertex in &template.vertices {
            vertices.extend_from_slice(&vertex[0].to_le_bytes());
            vertices.extend_from_slice(&vertex[1].to_le_bytes());
        }
        let mut indices = Vec::with_capacity(index_bytes as usize);
        for index in &template.indices {
            indices.extend_from_slice(&index.to_le_bytes());
        }
        if let Some(buffer) = self.mesh_buffer.as_ref() {
            queue.write_buffer(buffer, 0, &vertices);
            stats.upload_calls += 1;
            stats.instance_upload_bytes += vertex_bytes;
        }
        if let Some(buffer) = self.index_buffer.as_ref() {
            queue.write_buffer(buffer, 0, &indices);
            stats.upload_calls += 1;
            stats.instance_upload_bytes += index_bytes;
        }
        if rebuilt {
            self.bind_group = None;
        }
        Ok(stats)
    }
}

fn grow(required: u64) -> u64 {
    required
        .next_power_of_two()
        .max(MIN_BUFFER_BYTES)
        .max(required)
}

fn storage_buffer_limit(device: &wgpu::Device) -> u64 {
    device
        .limits()
        .max_buffer_size
        .min(device.limits().max_storage_buffer_binding_size)
}

/// The largest instance count a device can hold in one buffer.
pub fn capacity_for(device: &wgpu::Device) -> u64 {
    storage_buffer_limit(device) / INSTANCE_STRIDE_BYTES
}

#[cfg(test)]
mod tests {
    use super::{INSTANCE_STRIDE_BYTES, Revisions, grow};

    #[test]
    fn growth_is_a_power_of_two_at_least_the_request() {
        assert_eq!(grow(1), 4096);
        assert_eq!(grow(5000), 8192);
        assert_eq!(grow(100_000), 131_072);
    }

    #[test]
    fn revisions_default_to_zero() {
        let revisions = Revisions::default();
        assert_eq!(revisions.position, 0);
        assert_eq!(revisions.shape, 0);
    }

    #[test]
    fn instance_stride_is_64_bytes() {
        assert_eq!(INSTANCE_STRIDE_BYTES, 64);
    }
}
