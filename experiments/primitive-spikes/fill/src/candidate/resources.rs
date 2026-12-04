//! Resident GPU resources for one fill mesh: point buffer, index buffer,
//! bind group and the revision bookkeeping that decides what a frame rewrites.
//!
//! # Ownership
//!
//! One [`FillResources`] per artist. The buffers grow by doubling and are never
//! shrunk, so a steady-state frame allocates nothing. The bind group is rebuilt
//! only when a buffer object is replaced or the artist's uniform block index
//! moves, never per frame.
//!
//! # Revisions
//!
//! Five independent revisions decide the work of one frame:
//!
//! | revision | changes when | a change forces |
//! |---|---|---|
//! | `data` | a vertex moved | point upload |
//! | `topology` | the index list changed | index upload |
//! | `style` | colour or alpha changed | uniform only |
//! | `transform` | the view moved | uniform only |
//! | `order` | the painter rank moved | uniform only |
//!
//! A frame rewrites a buffer only when the matching revision differs from the
//! resident one, so the counters a caller reads are real: `point_upload_bytes`
//! and `index_upload_bytes` count the writes that happened, not the writes a
//! design document claims.
//!
//! # Commit transaction
//!
//! [`FillResources::prepare`] stages work and publishes nothing. The caller
//! then either [`FillResources::commit`]s the staged revisions (the frame was
//! submitted) or [`FillResources::abort`]s them (the frame was dropped, or the
//! submit failed). Until the commit, `is_current` keeps reporting the previous
//! resident revisions, so a retry after an aborted frame redoes exactly the work
//! the abort discarded. An earlier revision published resident revisions inside
//! `prepare`, which made an abandoned frame look resident.

use super::mesh::Mesh;
use super::pipeline::{FillUniform, UNIFORM_STRIDE_BYTES, uniform_offset};
use super::precision::{Anchor, choose_anchor, encode_local};
use super::request::{FillColor, FillError};

/// Bytes per encoded point: two `f32`.
pub const POINT_STRIDE_BYTES: u64 = 8;

/// Bytes per index: one `u32`.
pub const INDEX_STRIDE_BYTES: u64 = 4;

/// Smallest buffer the resource allocates.
const MIN_BUFFER_BYTES: u64 = 256;

/// Revisions that decide a frame's GPU work.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Revisions {
    /// Vertex positions.
    pub data: u64,
    /// Triangle indices.
    pub topology: u64,
    /// Colour and alpha.
    pub style: u64,
    /// View transform.
    pub transform: u64,
    /// Painter rank.
    pub order: u64,
}

/// Which point layout the resident point buffer holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ExpansionMode {
    /// One record per ring point, drawn through the index buffer. This is the
    /// production shape: a point is uploaded once however many triangles use it.
    #[default]
    Indexed,
    /// One record per triangle corner, drawn without an index buffer. Kept as
    /// the F2 comparison arm so the indexed route can be measured against the
    /// route this spike shipped first.
    Expanded,
}

impl ExpansionMode {
    /// Stable name used in evidence files.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Indexed => "indexed",
            Self::Expanded => "expanded",
        }
    }
}

/// Counters from one prepare call.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PrepareStats {
    /// Point bytes written this call.
    pub point_upload_bytes: u64,
    /// Index bytes written this call.
    pub index_upload_bytes: u64,
    /// `Queue::write_buffer` calls issued this call.
    pub upload_calls: u64,
    /// Buffers created this call.
    pub buffer_creations: u32,
    /// Bind groups created this call.
    pub bind_group_creations: u32,
    /// Triangles whose indices were produced this call.
    pub triangles_tessellated: u64,
    /// Vertices encoded this call.
    pub vertices_encoded: u64,
}

/// Per-frame appearance values one prepare call needs.
///
/// Grouping them keeps the prepare signature inside clippy's argument budget
/// and makes the uniform's inputs explicit: the anchor comes from the points,
/// and these three come from the frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrameLook {
    /// Target size in physical pixels.
    pub viewport: [f32; 2],
    /// Authored colour.
    pub colour: FillColor,
    /// Painter rank, which decides the depth value.
    pub rank: u32,
}

/// GPU handles one prepare call borrows.
///
/// Grouping them keeps the prepare signature readable and makes it obvious that
/// the resources never own a device, queue or layout: they borrow the frame's.
#[derive(Clone, Copy)]
pub struct PrepareGpu<'a> {
    /// Device that creates buffers and bind groups.
    pub device: &'a wgpu::Device,
    /// Queue that receives the uploads.
    pub queue: &'a wgpu::Queue,
    /// Layout the bind group is built from.
    pub layout: &'a wgpu::BindGroupLayout,
    /// Shared uniform buffer the bind group binds.
    pub uniform: &'a wgpu::Buffer,
}

/// One resident fill mesh.
pub struct FillResources {
    point_buffer: Option<wgpu::Buffer>,
    index_buffer: Option<wgpu::Buffer>,
    bind_group: Option<wgpu::BindGroup>,
    point_capacity: u64,
    index_capacity: u64,
    expanded: Vec<u8>,
    anchor: Anchor,
    resident_data: Option<u64>,
    resident_topology: Option<u64>,
    resident_points: usize,
    resident_indices: usize,
    resident_vertices: usize,
    buffer_generation: u64,
    mode: ExpansionMode,
    uniform: FillUniform,
    uniform_slot: u64,
    uniform_bound_slot: Option<u64>,
    pending_data: Option<u64>,
    pending_topology: Option<u64>,
    pending_uniform: bool,
}

impl FillResources {
    /// Empty resources; no buffer exists until the first prepare.
    pub fn new() -> Self {
        Self {
            point_buffer: None,
            index_buffer: None,
            bind_group: None,
            point_capacity: 0,
            index_capacity: 0,
            expanded: Vec::new(),
            anchor: Anchor {
                anchor: [0.0, 0.0],
                max_local: 0.0,
            },
            resident_data: None,
            resident_topology: None,
            resident_points: 0,
            resident_indices: 0,
            resident_vertices: 0,
            buffer_generation: 0,
            mode: ExpansionMode::Indexed,
            uniform: FillUniform {
                anchor: [0.0, 0.0],
                viewport: [0.0, 0.0],
                color: [0.0, 0.0, 0.0, 0.0],
                depth: 1.0,
            },
            uniform_slot: 0,
            uniform_bound_slot: None,
            pending_data: None,
            pending_topology: None,
            pending_uniform: false,
        }
    }

    /// Select the point layout this artist uploads.
    pub fn set_mode(&mut self, mode: ExpansionMode) {
        if self.mode != mode {
            self.mode = mode;
            self.resident_data = None;
            self.pending_data = None;
        }
    }

    /// Point layout this artist uploads.
    pub fn mode(&self) -> ExpansionMode {
        self.mode
    }

    /// Anchor the resident points were encoded against.
    pub fn anchor(&self) -> Anchor {
        self.anchor
    }

    /// Uniform values this artist's bind group names.
    pub fn uniform(&self) -> FillUniform {
        self.uniform
    }

    /// Uniform block index this artist's bind group names.
    pub fn uniform_slot(&self) -> u64 {
        self.uniform_slot
    }

    /// Move this artist to a different uniform block.
    ///
    /// The next prepare rebuilds the bind group, because the group names a byte
    /// offset and that offset just changed.
    pub fn set_uniform_slot(&mut self, slot: u64) {
        self.uniform_slot = slot;
    }

    /// Resident point count.
    pub fn resident_points(&self) -> usize {
        self.resident_points
    }

    /// Resident index count.
    pub fn resident_indices(&self) -> usize {
        self.resident_indices
    }

    /// Vertex count the point buffer holds.
    pub fn resident_vertices(&self) -> usize {
        self.resident_vertices
    }

    /// Allocated point bytes.
    pub fn point_capacity(&self) -> u64 {
        self.point_capacity
    }

    /// Allocated index bytes.
    pub fn index_capacity(&self) -> u64 {
        self.index_capacity
    }

    /// Point buffer, once one exists.
    pub fn point_buffer(&self) -> Option<&wgpu::Buffer> {
        self.point_buffer.as_ref()
    }

    /// Index buffer, once one exists.
    pub fn index_buffer(&self) -> Option<&wgpu::Buffer> {
        self.index_buffer.as_ref()
    }

    /// Bind group, once one exists.
    pub fn bind_group(&self) -> Option<&wgpu::BindGroup> {
        self.bind_group.as_ref()
    }

    /// Vertex or index count to draw on `route`, or `None` when nothing is
    /// resident yet.
    ///
    /// The indexed routes draw one invocation per index-list entry; the
    /// expanded route draws one invocation per triangle corner, which is the
    /// same number because the index list has one entry per corner.
    pub fn draw_vertex_count(&self, route: super::encode::DrawRoute) -> Option<u32> {
        let count = match route {
            super::encode::DrawRoute::HardwareIndexed | super::encode::DrawRoute::StoragePull => {
                self.resident_indices
            }
            super::encode::DrawRoute::Expanded => self.resident_vertices,
        };
        Some(count as u32)
    }

    /// Whether the bind group still names the uniform block this artist last
    /// staged.
    pub fn uniform_is_bound(&self) -> bool {
        self.uniform_bound_slot == Some(self.uniform_slot)
    }

    /// Drop every buffer and bind group.
    pub fn clear(&mut self) {
        self.point_buffer = None;
        self.index_buffer = None;
        self.bind_group = None;
        self.point_capacity = 0;
        self.index_capacity = 0;
        self.resident_data = None;
        self.resident_topology = None;
        self.resident_points = 0;
        self.resident_indices = 0;
        self.resident_vertices = 0;
        self.uniform_bound_slot = None;
        self.pending_data = None;
        self.pending_topology = None;
        self.pending_uniform = false;
        self.buffer_generation = self.buffer_generation.wrapping_add(1);
    }

    /// Stage one mesh for drawing.
    ///
    /// `display_points` are the mesh's ring points already mapped to display
    /// pixels. `topology` is the revision of the index list and `data` the
    /// revision of the vertex positions. `uniform` and `uniform_slot` name the
    /// 64-byte block this artist's bind group must bind.
    ///
    /// The point buffer is rewritten when `data` differs from the resident
    /// revision; the index buffer when `topology` differs. Both are skipped on
    /// a frame that changed neither, which is what makes a transform-only or
    /// style-only frame upload zero bytes.
    ///
    /// Nothing is published as resident here: the caller must [`Self::commit`]
    /// or [`Self::abort`] the staged work.
    ///
    /// # Errors
    ///
    /// [`FillError::LimitExceeded`] when a buffer would exceed the device's
    /// storage binding limit, and [`FillError::LimitExceeded`] naming
    /// `fill index` when the index list points outside the point array.
    pub fn prepare(
        &mut self,
        gpu: PrepareGpu<'_>,
        mesh: &Mesh,
        display_points: &[[f64; 2]],
        revisions: Revisions,
        look: FrameLook,
    ) -> Result<PrepareStats, FillError> {
        let PrepareGpu {
            device,
            queue,
            layout,
            uniform: uniform_buffer,
        } = gpu;
        let mut stats = PrepareStats::default();
        // The anchor is decided here, before the uniform is built, because the
        // uniform carries it. Reading the anchor from a previous prepare would
        // shift every point by the difference between two anchors, which is a
        // silent geometry error rather than a visible failure.
        let anchor = choose_anchor(display_points);
        let uniform = FillUniform {
            anchor: [anchor.anchor[0] as f32, anchor.anchor[1] as f32],
            viewport: look.viewport,
            color: look.colour.encoded(),
            depth: FillUniform::depth_for(look.rank),
        };
        let uniform_slot = self.uniform_slot;
        let limit = storage_buffer_limit(device);
        let point_records = match self.mode {
            ExpansionMode::Indexed => display_points.len(),
            ExpansionMode::Expanded => mesh.indices.len(),
        };
        let point_bytes = (point_records as u64).saturating_mul(POINT_STRIDE_BYTES);
        let index_bytes = (mesh.indices.len() as u64).saturating_mul(INDEX_STRIDE_BYTES);
        if point_bytes > limit {
            return Err(FillError::LimitExceeded {
                resource: "fill point bytes",
                required: point_bytes,
                limit,
            });
        }
        if index_bytes > limit {
            return Err(FillError::LimitExceeded {
                resource: "fill index bytes",
                required: index_bytes,
                limit,
            });
        }
        let mut rebuilt = false;
        if self.point_capacity < point_bytes {
            self.point_capacity = grow(point_bytes);
            self.point_buffer = Some(create_storage(
                device,
                "PlotQ fill points",
                self.point_capacity,
            ));
            self.buffer_generation = self.buffer_generation.wrapping_add(1);
            stats.buffer_creations += 1;
            self.resident_data = None;
            rebuilt = true;
        }
        if self.index_capacity < index_bytes {
            self.index_capacity = grow(index_bytes);
            self.index_buffer = Some(create_index(device, "PlotQ fill indices", self.index_capacity));
            self.buffer_generation = self.buffer_generation.wrapping_add(1);
            stats.buffer_creations += 1;
            self.resident_topology = None;
            rebuilt = true;
        }
        if self.resident_data != Some(revisions.data) {
            self.expanded.clear();
            match self.mode {
                ExpansionMode::Indexed => {
                    for point in display_points {
                        let local = encode_local(*point, &anchor);
                        self.expanded.extend_from_slice(&local[0].to_le_bytes());
                        self.expanded.extend_from_slice(&local[1].to_le_bytes());
                    }
                }
                ExpansionMode::Expanded => {
                    for index in &mesh.indices {
                        let point = display_points.get(*index as usize).copied().ok_or(
                            FillError::LimitExceeded {
                                resource: "fill index",
                                required: u64::from(*index),
                                limit: display_points.len() as u64,
                            },
                        )?;
                        let local = encode_local(point, &anchor);
                        self.expanded.extend_from_slice(&local[0].to_le_bytes());
                        self.expanded.extend_from_slice(&local[1].to_le_bytes());
                    }
                }
            }
            if let Some(buffer) = self.point_buffer.as_ref() {
                queue.write_buffer(buffer, 0, &self.expanded);
                stats.upload_calls += 1;
                stats.point_upload_bytes = self.expanded.len() as u64;
            }
            self.anchor = anchor;
            self.pending_data = Some(revisions.data);
            self.resident_points = display_points.len();
            self.resident_vertices = mesh.indices.len();
            stats.vertices_encoded = point_records as u64;
        }
        if self.resident_topology != Some(revisions.topology) {
            let mut bytes = Vec::with_capacity(mesh.indices.len() * INDEX_STRIDE_BYTES as usize);
            for index in &mesh.indices {
                bytes.extend_from_slice(&index.to_le_bytes());
            }
            if let Some(buffer) = self.index_buffer.as_ref() {
                queue.write_buffer(buffer, 0, &bytes);
                stats.upload_calls += 1;
                stats.index_upload_bytes = bytes.len() as u64;
            }
            self.pending_topology = Some(revisions.topology);
            self.resident_indices = mesh.indices.len();
            stats.triangles_tessellated = mesh.triangle_count() as u64;
        }
        if self.uniform != uniform {
            self.uniform = uniform;
            self.pending_uniform = true;
        }
        let bind_group_stale =
            rebuilt || self.bind_group.is_none() || self.uniform_bound_slot != Some(uniform_slot);
        if bind_group_stale {
            let points = self
                .point_buffer
                .as_ref()
                .ok_or(FillError::AllocationFailed)?;
            let indices = self
                .index_buffer
                .as_ref()
                .ok_or(FillError::AllocationFailed)?;
            let offset = uniform_offset(uniform_slot);
            self.bind_group = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("PlotQ fill bind group"),
                layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                            buffer: uniform_buffer,
                            offset,
                            size: std::num::NonZeroU64::new(UNIFORM_STRIDE_BYTES),
                        }),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: points.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: indices.as_entire_binding(),
                    },
                ],
            }));
            self.uniform_bound_slot = Some(uniform_slot);
            stats.bind_group_creations += 1;
        }
        Ok(stats)
    }

    /// Publish the staged revisions as resident.
    pub fn commit(&mut self) {
        if let Some(data) = self.pending_data.take() {
            self.resident_data = Some(data);
        }
        if let Some(topology) = self.pending_topology.take() {
            self.resident_topology = Some(topology);
        }
        self.pending_uniform = false;
    }

    /// Discard the staged revisions; the next prepare redoes the work.
    pub fn abort(&mut self) {
        self.pending_data = None;
        self.pending_topology = None;
        self.pending_uniform = false;
    }

    /// Whether staged work is waiting for a commit.
    pub fn has_pending(&self) -> bool {
        self.pending_data.is_some() || self.pending_topology.is_some() || self.pending_uniform
    }

    /// Adopt a new anchor and re-encode the resident points against it.
    ///
    /// This is the view path: the anchor is the display-space centre of the
    /// mesh, and a pan or zoom moves that centre. Adopting the new anchor and
    /// rewriting the local offsets is what makes a transform-only frame move
    /// the geometry without a data revision. The upload is real, so the
    /// counters report it; a route that wants zero upload on transform has to
    /// carry the view transform in the uniform instead, which this spike does
    /// not do.
    ///
    /// # Errors
    ///
    /// [`FillError::LimitExceeded`] when the re-encoded points exceed the
    /// resident point buffer.
    pub fn reanchor(
        &mut self,
        queue: &wgpu::Queue,
        display_points: &[[f64; 2]],
        mesh: &Mesh,
    ) -> Result<PrepareStats, FillError> {
        let mut stats = PrepareStats::default();
        let anchor = choose_anchor(display_points);
        self.expanded.clear();
        match self.mode {
            ExpansionMode::Indexed => {
                for point in display_points {
                    let local = encode_local(*point, &anchor);
                    self.expanded.extend_from_slice(&local[0].to_le_bytes());
                    self.expanded.extend_from_slice(&local[1].to_le_bytes());
                }
            }
            ExpansionMode::Expanded => {
                for index in &mesh.indices {
                    let point = display_points.get(*index as usize).copied().ok_or(
                        FillError::LimitExceeded {
                            resource: "fill index",
                            required: u64::from(*index),
                            limit: display_points.len() as u64,
                        },
                    )?;
                    let local = encode_local(point, &anchor);
                    self.expanded.extend_from_slice(&local[0].to_le_bytes());
                    self.expanded.extend_from_slice(&local[1].to_le_bytes());
                }
            }
        }
        if self.expanded.len() as u64 > self.point_capacity {
            return Err(FillError::LimitExceeded {
                resource: "fill point bytes",
                required: self.expanded.len() as u64,
                limit: self.point_capacity,
            });
        }
        if let Some(buffer) = self.point_buffer.as_ref() {
            queue.write_buffer(buffer, 0, &self.expanded);
            stats.upload_calls += 1;
            stats.point_upload_bytes = self.expanded.len() as u64;
        }
        self.anchor = anchor;
        self.uniform.anchor = [anchor.anchor[0] as f32, anchor.anchor[1] as f32];
        self.pending_uniform = true;
        stats.vertices_encoded = self.expanded.len() as u64 / POINT_STRIDE_BYTES;
        Ok(stats)
    }

    /// Whether the resident mesh matches these revisions.
    pub fn is_current(&self, revisions: Revisions) -> bool {
        self.resident_data == Some(revisions.data)
            && self.resident_topology == Some(revisions.topology)
    }
}

impl Default for FillResources {
    fn default() -> Self {
        Self::new()
    }
}

fn grow(required: u64) -> u64 {
    required
        .next_power_of_two()
        .max(MIN_BUFFER_BYTES)
        .max(required)
}

fn create_storage(device: &wgpu::Device, label: &str, size: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn create_index(device: &wgpu::Device, label: &str, size: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size,
        usage: wgpu::BufferUsages::INDEX
            | wgpu::BufferUsages::STORAGE
            | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn storage_buffer_limit(device: &wgpu::Device) -> u64 {
    device
        .limits()
        .max_buffer_size
        .min(device.limits().max_storage_buffer_binding_size)
}

#[cfg(test)]
mod tests {
    use super::{INDEX_STRIDE_BYTES, POINT_STRIDE_BYTES, Revisions, grow};

    #[test]
    fn strides_match_the_shader_layout() {
        assert_eq!(POINT_STRIDE_BYTES, 8);
        assert_eq!(INDEX_STRIDE_BYTES, 4);
    }

    #[test]
    fn growth_is_a_power_of_two_at_least_the_request() {
        assert_eq!(grow(1), 256);
        assert_eq!(grow(300), 512);
        assert_eq!(grow(1000), 1024);
    }

    #[test]
    fn revisions_default_to_zero() {
        let revisions = Revisions::default();
        assert_eq!(revisions.data, 0);
        assert_eq!(revisions.topology, 0);
        assert_eq!(revisions.style, 0);
        assert_eq!(revisions.transform, 0);
        assert_eq!(revisions.order, 0);
    }
}
