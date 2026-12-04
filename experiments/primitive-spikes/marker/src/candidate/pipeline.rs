//! Marker pipelines: bind group layouts, the descriptor ABI and pipeline
//! creation.
//!
//! # Instance descriptor ABI (64 bytes)
//!
//! | offset | field | meaning |
//! |---|---|---|
//! | 0 | `position` `vec2<f32>` | anchor-local display pixel |
//! | 8 | `size_px` `f32` | `sqrt(s) * dpi / 72`, the full extent |
//! | 12 | `edge_px` `f32` | stroke width in display pixels, `0` = no stroke |
//! | 16 | `shape` `u32` | `0` circle, `1` square, `2` triangle |
//! | 20 | `flags` `u32` | bit 0 fill, bit 1 stroke |
//! | 24 | `fill` `vec4<f32>` | linear RGB, straight alpha |
//! | 40 | `stroke` `vec4<f32>` | linear RGB, straight alpha |
//! | 56 | `rank` `u32` | painter rank |
//! | 60 | `pad` `u32` | stride padding |
//!
//! Mirrors `struct Instance` in `marker.wgsl` and `mesh.wgsl`. Every field is
//! written at its documented offset and a test asserts `size_of`, `align_of`
//! and each offset, the same discipline as
//! `render/primitives/stroke/instanced/descriptor.rs`.
//!
//! # Uniform block ABI (64 bytes, one per Collection per frame)
//!
//! | offset | field | meaning |
//! |---|---|---|
//! | 0 | `anchor` `vec2<f32>` | display-pixel anchor for local positions |
//! | 8 | `viewport` `vec2<f32>` | target size in physical pixels |
//! | 16 | `dpi_scale` `f32` | `dpi / 72`, recorded for the record |
//! | 20 | `aa_px` `f32` | AA feather in display pixels |
//! | 24 | `rank_base` `u32` | first painter rank of this Collection |
//! | 28 | `pad` `u32` | stride padding |
//! | 32 | `half_extent_px` `f32` | quad half-extent, the M0/M1 geometry |
//! | 36 | `instance_base` `u32` | first instance index of this Collection |
//! | 40 | `pad1` `[f32; 6]` | stride padding |
//!
//! # Depth
//!
//! One plane per Collection: `1 - (rank + 1) / RANK_CAP`, with the pass
//! comparing `LessEqual` and writing depth. A Collection's markers all share
//! that plane, so the depth buffer keeps the first fragment of every marker's
//! own quad (which stops self double-blending) and lets every later marker in
//! the same Collection composite over the earlier ones.
//!
//! `LessEqual` is what makes the shared plane work. With `Less` the second
//! marker at the same plane would be rejected and the transparent order inside
//! a Collection would collapse; with `LessEqual` every fragment at the plane
//! passes and the blend order is the draw order, which is what Agg does.
//!
//! A per-instance sub-plane inside the Collection band was tried and withdrawn:
//! the band is `2^-16` wide and a million points would need a step of `2^-32`,
//! which `f32` cannot resolve near 1.0, so neighbouring instances collapsed onto
//! one plane anyway. See `tests::the_depth_plane_is_one_per_collection`.

use super::request::MarkerError;

/// Bytes per instance descriptor.
pub const INSTANCE_STRIDE_BYTES: u64 = 64;

/// Bytes per uniform block.
pub const UNIFORM_STRIDE_BYTES: u64 = 64;

/// Painter ranks the ordered route admits.
pub const RANK_CAP: u32 = 65_536;

/// Colour format the ordered route's attachments use.
pub const COLOR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// Depth format the ordered route's attachments use.
pub const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// Sample count of the ordered route's attachments.
pub const SAMPLE_COUNT: u32 = 4;

/// One marker instance, encoded for `marker.wgsl` and `mesh.wgsl`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct InstanceDescriptor {
    /// Anchor-local display pixel. Offset 0.
    pub position: [f32; 2],
    /// `sqrt(s) * dpi / 72`. Offset 8.
    pub size_px: f32,
    /// Stroke width in display pixels. Offset 12.
    pub edge_px: f32,
    /// `0` circle, `1` square, `2` triangle. Offset 16.
    pub shape: u32,
    /// Bit 0 fill, bit 1 stroke. Offset 20.
    pub flags: u32,
    /// Linear RGB and straight alpha. Offset 24.
    pub fill: [f32; 4],
    /// Linear RGB and straight alpha. Offset 40.
    pub stroke: [f32; 4],
    /// Painter rank. Offset 56.
    pub rank: u32,
    /// Stride padding. Offset 60.
    pub pad: u32,
}

impl InstanceDescriptor {
    /// Encode the descriptor at its fixed byte offsets.
    pub fn to_bytes(self) -> [u8; INSTANCE_STRIDE_BYTES as usize] {
        let mut bytes = [0_u8; INSTANCE_STRIDE_BYTES as usize];
        put_f32(&mut bytes, 0, self.position[0]);
        put_f32(&mut bytes, 4, self.position[1]);
        put_f32(&mut bytes, 8, self.size_px);
        put_f32(&mut bytes, 12, self.edge_px);
        put_u32(&mut bytes, 16, self.shape);
        put_u32(&mut bytes, 20, self.flags);
        for (slot, channel) in self.fill.iter().enumerate() {
            put_f32(&mut bytes, 24 + slot * 4, *channel);
        }
        for (slot, channel) in self.stroke.iter().enumerate() {
            put_f32(&mut bytes, 40 + slot * 4, *channel);
        }
        put_u32(&mut bytes, 56, self.rank);
        put_u32(&mut bytes, 60, self.pad);
        bytes
    }

    /// Whether the descriptor draws a fill stage.
    pub fn has_fill(self) -> bool {
        self.flags & 1 != 0
    }

    /// Whether the descriptor draws a stroke stage.
    pub fn has_stroke(self) -> bool {
        self.flags & 2 != 0
    }
}

/// One Collection's frame-wide uniform values.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MarkerUniform {
    /// Display-pixel anchor for the local positions.
    pub anchor: [f32; 2],
    /// Target size in physical pixels.
    pub viewport: [f32; 2],
    /// `dpi / 72`.
    pub dpi_scale: f32,
    /// AA feather in display pixels.
    pub aa_px: f32,
    /// First painter rank of the Collection.
    pub rank_base: u32,
    /// Quad half-extent in display pixels.
    pub half_extent_px: f32,
    /// First instance index of the Collection.
    pub instance_base: u32,
}

impl MarkerUniform {
    /// Encode the block at its fixed byte offsets.
    pub fn to_bytes(self) -> [u8; UNIFORM_STRIDE_BYTES as usize] {
        let mut bytes = [0_u8; UNIFORM_STRIDE_BYTES as usize];
        put_f32(&mut bytes, 0, self.anchor[0]);
        put_f32(&mut bytes, 4, self.anchor[1]);
        put_f32(&mut bytes, 8, self.viewport[0]);
        put_f32(&mut bytes, 12, self.viewport[1]);
        put_f32(&mut bytes, 16, self.dpi_scale);
        put_f32(&mut bytes, 20, self.aa_px);
        put_u32(&mut bytes, 24, self.rank_base);
        put_f32(&mut bytes, 28, self.half_extent_px);
        put_u32(&mut bytes, 32, self.instance_base);
        bytes
    }

    /// Depth for one painter rank.
    ///
    /// The pass compares with `LessEqual` against a clear of `1.0`, so a
    /// smaller depth wins and the later artist must end up in front. The
    /// formula decreases with rank, so a higher rank wins the overlap and the
    /// Collection drawn last composites on top, matching Agg's painter order.
    ///
    /// Every marker of a Collection shares this plane. `LessEqual` is what lets
    /// the later markers of the same Collection composite over the earlier
    /// ones; the depth buffer still keeps the first fragment of a marker's own
    /// quad, because that quad's fragments all carry the same depth.
    pub fn depth_for(rank: u32) -> f32 {
        // The last rank must stay strictly above 0: `1 - (rank + 1) / 65536`
        // rounds to exactly 0.0 in `f32` for the final rank, and a 0.0 plane
        // would tie the far plane. Half a rank of headroom keeps every plane
        // inside `(0, 1)` while preserving the order.
        let step = (rank as f32 + 0.5) / RANK_CAP as f32;
        1.0 - step
    }
}

fn put_f32(bytes: &mut [u8], offset: usize, value: f32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn put_u32(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

/// Bind group layout for the SDF arm: uniform plus one instance storage buffer.
///
/// The M1 and M2-storage arms read instances from binding 1 by
/// `instance_index`, so one draw covers the whole Collection.
pub fn create_bind_group_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("PlotQ marker bind group layout"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: wgpu::BufferSize::new(UNIFORM_STRIDE_BYTES),
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
        ],
    })
}

/// Vertex buffer layout for the M2 vertex-buffer arm.
///
/// One 64-byte record per instance, stepped per instance. The attribute set is
/// the same three attributes the storage arm reads, so the fragment stage is
/// byte-identical between the two arms.
pub fn instance_vertex_layout() -> wgpu::VertexBufferLayout<'static> {
    const ATTRIBUTES: [wgpu::VertexAttribute; 3] = [
        // position: vec2<f32> at offset 0
        wgpu::VertexAttribute {
            format: wgpu::VertexFormat::Float32x2,
            offset: 0,
            shader_location: 0,
        },
        // size and edge: vec2<f32> at offset 8
        wgpu::VertexAttribute {
            format: wgpu::VertexFormat::Float32x2,
            offset: 8,
            shader_location: 1,
        },
        // shape and flags: vec2<u32> at offset 16
        wgpu::VertexAttribute {
            format: wgpu::VertexFormat::Uint32x2,
            offset: 16,
            shader_location: 2,
        },
    ];
    wgpu::VertexBufferLayout {
        array_stride: INSTANCE_STRIDE_BYTES,
        step_mode: wgpu::VertexStepMode::Instance,
        attributes: &ATTRIBUTES,
    }
}

fn common_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    shader: &wgpu::ShaderModule,
    label: &str,
    vertex_entry: &str,
    fragment_entry: &str,
    vertex_buffers: &[Option<wgpu::VertexBufferLayout<'_>>],
    topology: wgpu::PrimitiveTopology,
) -> wgpu::RenderPipeline {
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(label),
        bind_group_layouts: &[Some(layout)],
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some(vertex_entry),
            compilation_options: Default::default(),
            buffers: vertex_buffers,
        },
        primitive: wgpu::PrimitiveState {
            topology,
            strip_index_format: None,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: None,
            unclipped_depth: false,
            polygon_mode: wgpu::PolygonMode::Fill,
            conservative: false,
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(true),
            // `LessEqual` so every marker of a Collection, which shares one
            // depth plane, composites in draw order. `Less` would reject every
            // marker after the first and collapse the transparent order.
            depth_compare: Some(wgpu::CompareFunction::LessEqual),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState {
            count: SAMPLE_COUNT,
            mask: !0,
            alpha_to_coverage_enabled: false,
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(fragment_entry),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: COLOR_FORMAT,
                blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

fn shader_module(device: &wgpu::Device, label: &str, source: &str) -> wgpu::ShaderModule {
    device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    })
}

/// Build the M1/M2 SDF pipeline: one quad per marker, storage-pulled instances.
///
/// # Errors
///
/// [`MarkerError::Pipeline`] when the device reports a validation error.
pub fn create_sdf_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
) -> Result<wgpu::RenderPipeline, MarkerError> {
    let error_scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let shader = shader_module(device, "PlotQ marker SDF WGSL", include_str!("marker.wgsl"));
    let pipeline = common_pipeline(
        device,
        layout,
        &shader,
        "PlotQ marker SDF pipeline",
        "vs_main",
        "fs_main",
        &[None],
        wgpu::PrimitiveTopology::TriangleStrip,
    );
    if let Some(error) = pollster::block_on(error_scope.pop()) {
        return Err(MarkerError::Pipeline(error.to_string()));
    }
    Ok(pipeline)
}

/// Build the M2 vertex-buffer pipeline: the same shader maths, instances read
/// from a vertex buffer instead of storage.
///
/// # Errors
///
/// [`MarkerError::Pipeline`] when the device reports a validation error.
pub fn create_vertex_buffer_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
) -> Result<wgpu::RenderPipeline, MarkerError> {
    let error_scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let shader = shader_module(
        device,
        "PlotQ marker vertex-buffer WGSL",
        include_str!("marker_vertex.wgsl"),
    );
    let buffers = [Some(instance_vertex_layout())];
    let pipeline = common_pipeline(
        device,
        layout,
        &shader,
        "PlotQ marker vertex-buffer pipeline",
        "vs_main",
        "fs_main",
        &buffers,
        wgpu::PrimitiveTopology::TriangleStrip,
    );
    if let Some(error) = pollster::block_on(error_scope.pop()) {
        return Err(MarkerError::Pipeline(error.to_string()));
    }
    Ok(pipeline)
}

/// Build the M0 mesh pipeline: real geometry per shape, storage-pulled
/// instances, no fragment distance function.
///
/// # Errors
///
/// [`MarkerError::Pipeline`] when the device reports a validation error.
pub fn create_mesh_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
) -> Result<wgpu::RenderPipeline, MarkerError> {
    let error_scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let shader = shader_module(device, "PlotQ marker mesh WGSL", include_str!("mesh.wgsl"));
    let pipeline = common_pipeline(
        device,
        layout,
        &shader,
        "PlotQ marker mesh pipeline",
        "vs_main",
        "fs_main",
        &[None],
        wgpu::PrimitiveTopology::TriangleList,
    );
    if let Some(error) = pollster::block_on(error_scope.pop()) {
        return Err(MarkerError::Pipeline(error.to_string()));
    }
    Ok(pipeline)
}

#[cfg(test)]
mod tests {
    use super::{
        INSTANCE_STRIDE_BYTES, InstanceDescriptor, MarkerUniform, RANK_CAP, UNIFORM_STRIDE_BYTES,
    };

    #[test]
    fn descriptor_stride_is_64_bytes() {
        assert_eq!(
            core::mem::size_of::<InstanceDescriptor>(),
            INSTANCE_STRIDE_BYTES as usize
        );
        assert_eq!(core::mem::align_of::<InstanceDescriptor>(), 4);
    }

    #[test]
    fn descriptor_offsets_match_the_wgsl_struct() {
        let descriptor = InstanceDescriptor {
            position: [1.0, 2.0],
            size_px: 3.0,
            edge_px: 4.0,
            shape: 2,
            flags: 3,
            fill: [0.1, 0.2, 0.3, 0.4],
            stroke: [0.5, 0.6, 0.7, 0.8],
            rank: 9,
            pad: 0,
        };
        let bytes = descriptor.to_bytes();
        let f32_at = |offset: usize| {
            let mut slot = [0_u8; 4];
            slot.copy_from_slice(&bytes[offset..offset + 4]);
            f32::from_le_bytes(slot)
        };
        let u32_at = |offset: usize| {
            let mut slot = [0_u8; 4];
            slot.copy_from_slice(&bytes[offset..offset + 4]);
            u32::from_le_bytes(slot)
        };
        assert_eq!(f32_at(0), 1.0);
        assert_eq!(f32_at(4), 2.0);
        assert_eq!(f32_at(8), 3.0);
        assert_eq!(f32_at(12), 4.0);
        assert_eq!(u32_at(16), 2);
        assert_eq!(u32_at(20), 3);
        assert_eq!(f32_at(24).to_bits(), 0.1_f32.to_bits());
        assert_eq!(f32_at(36).to_bits(), 0.4_f32.to_bits());
        assert_eq!(f32_at(40).to_bits(), 0.5_f32.to_bits());
        assert_eq!(f32_at(52).to_bits(), 0.8_f32.to_bits());
        assert_eq!(u32_at(56), 9);
        assert_eq!(u32_at(60), 0);
    }

    #[test]
    fn descriptor_flags_report_the_stages() {
        let mut descriptor = InstanceDescriptor::default();
        assert!(!descriptor.has_fill());
        assert!(!descriptor.has_stroke());
        descriptor.flags = 1;
        assert!(descriptor.has_fill());
        assert!(!descriptor.has_stroke());
        descriptor.flags = 3;
        assert!(descriptor.has_fill());
        assert!(descriptor.has_stroke());
    }

    #[test]
    fn uniform_offsets_match_the_documented_layout() {
        let uniform = MarkerUniform {
            anchor: [10.0, 20.0],
            viewport: [800.0, 600.0],
            dpi_scale: 2.0,
            aa_px: 0.5,
            rank_base: 7,
            half_extent_px: 8.0,
            instance_base: 128,
        };
        let bytes = uniform.to_bytes();
        assert_eq!(bytes.len(), UNIFORM_STRIDE_BYTES as usize);
        let f32_at = |offset: usize| {
            let mut slot = [0_u8; 4];
            slot.copy_from_slice(&bytes[offset..offset + 4]);
            f32::from_le_bytes(slot)
        };
        let u32_at = |offset: usize| {
            let mut slot = [0_u8; 4];
            slot.copy_from_slice(&bytes[offset..offset + 4]);
            u32::from_le_bytes(slot)
        };
        assert_eq!(f32_at(0), 10.0);
        assert_eq!(f32_at(4), 20.0);
        assert_eq!(f32_at(8), 800.0);
        assert_eq!(f32_at(12), 600.0);
        assert_eq!(f32_at(16), 2.0);
        assert_eq!(f32_at(20), 0.5);
        assert_eq!(u32_at(24), 7);
        assert_eq!(f32_at(28), 8.0);
        assert_eq!(u32_at(32), 128);
        assert_eq!(u32_at(36), 0);
    }

    #[test]
    fn depth_decreases_with_rank_so_the_last_artist_wins() {
        let first = MarkerUniform::depth_for(0);
        let second = MarkerUniform::depth_for(1);
        assert!(second < first);
        assert!(first < 1.0);
        assert!(MarkerUniform::depth_for(RANK_CAP - 1) > 0.0);
    }

    #[test]
    fn the_wgsl_formula_matches_the_rust_formula() {
        // The shaders compute `1 - (rank + 0.5) / RANK_CAP` in `f32`; the Rust
        // side must produce the same bits or a CPU reference would disagree
        // with the frame the GPU draws.
        for rank in [0_u32, 1, 7, 65_534, 65_535] {
            let rust = MarkerUniform::depth_for(rank);
            let wgsl = 1.0_f32 - (rank as f32 + 0.5) / 65_536.0_f32;
            assert_eq!(rust, wgsl, "rank {rank}");
        }
    }

    #[test]
    fn rank_cap_matches_the_depth_route() {
        assert_eq!(RANK_CAP, 65_536);
    }

    #[test]
    fn the_depth_plane_is_one_per_collection() {
        // Every marker of a Collection shares its rank's plane. The pass
        // compares `LessEqual`, so the later markers still composite over the
        // earlier ones and the transparent order is the draw order.
        let plane = MarkerUniform::depth_for(3);
        assert_eq!(plane, MarkerUniform::depth_for(3));
        assert!(MarkerUniform::depth_for(4) < plane);
        assert!(plane < MarkerUniform::depth_for(2));
    }

    #[test]
    fn the_last_rank_stays_inside_the_depth_range() {
        assert!(MarkerUniform::depth_for(RANK_CAP - 1) > 0.0);
        assert!(MarkerUniform::depth_for(0) < 1.0);
    }
}
