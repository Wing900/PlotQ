//! Resident multi-Artist 3D scene. Backend owns preparation, submission and output.
use crate::{
    render::{
        Mesh3dVertex, OffscreenRenderer, RenderError, Scatter3dPoint, TARGET_FORMAT,
        backends::FigureSurface,
        primitives::{
            mesh3d::{DEPTH_FORMAT, ResidentMesh},
            scatter3d::ResidentScatter,
            stroke::{
                LineTargetInfo,
                projected3d::{ProjectedStroke3d, Stroke3dPipeline, Stroke3dStyle},
            },
            text::resident::{FlushOutcome, OverlayLabel},
        },
        projection3d::{ProjectionPipeline, ResidentSegments},
    },
    solve::camera3d::{Camera3dRequest, solve_camera3d},
    text::TextService,
};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Complete replacement for one changed object. Unchanged objects need no payload.
pub enum Scene3dChange {
    /// Owned polyline coordinates and opaque style.
    Line {
        /// Scene-local identity.
        id: u64,
        /// Data coordinates, with non-finite separators for independent runs.
        /// None retains the existing source buffer for a style-only replacement.
        points: Option<Vec<[f64; 3]>>,
        /// Physical style and canonical projected bounds.
        style: Stroke3dStyle,
    },
    /// Owned circles, uniform diameter in physical pixels.
    Scatter {
        /// Scene-local identity.
        id: u64,
        /// Owned circle positions and colors.
        points: Vec<Scatter3dPoint>,
        /// Uniform physical-pixel diameter.
        diameter: f32,
    },
    /// Opaque triangulated surface.
    Mesh {
        /// Scene-local identity.
        id: u64,
        /// Owned data-space vertices and colors.
        vertices: Vec<Mesh3dVertex>,
        /// Triangle-list indices.
        indices: Vec<u32>,
    },
}

enum Object {
    Line {
        source: Arc<ResidentSegments>,
        draw: ProjectedStroke3d,
        style: Stroke3dStyle,
    },
    Scatter(Box<ResidentScatter>),
    Mesh(ResidentMesh),
}

struct SceneDelta {
    bytes: u64,
    replaced: Vec<u64>,
    previous: HashMap<u64, Object>,
    previous_size: [u32; 2],
}

/// Device-bound scene resources. Drop releases all geometry; no window ownership.
pub struct Scene3d {
    device: wgpu::Device,
    projection: ProjectionPipeline,
    stroke: Stroke3dPipeline,
    scatter: wgpu::RenderPipeline,
    mesh: wgpu::RenderPipeline,
    objects: HashMap<u64, Object>,
    size: [u32; 2],
    depth: wgpu::TextureView,
}

/// A submitted scene's source and ordering transfers (excluding text).
#[derive(Default)]
pub struct Scene3dReceipt {
    /// Source position/color/index payload bytes installed this frame.
    pub geometry_upload_bytes: u64,
    /// Dynamic scatter order bytes.
    pub index_upload_bytes: u64,
    /// Camera uniform bytes written.
    pub camera_upload_bytes: u64,
    /// Resident Artist count, including optional axes geometry.
    pub object_count: usize,
}

fn error(e: impl std::fmt::Display) -> RenderError {
    RenderError::Figure(e.to_string())
}
fn depth(renderer: &OffscreenRenderer) -> wgpu::TextureView {
    renderer
        .device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("GX managed scene depth"),
            size: wgpu::Extent3d {
                width: renderer.width,
                height: renderer.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: renderer.info.sample_count,
            dimension: wgpu::TextureDimension::D2,
            format: DEPTH_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        })
        .create_view(&Default::default())
}

/// One scene transaction, with an optional standard Figure surface.
pub struct Scene3dFrame<'a> {
    /// Camera in data coordinates.
    pub camera: Camera3dRequest,
    /// Projected coordinates corresponding to the full framebuffer.
    pub bounds: [[f64; 2]; 2],
    /// Top-left physical-pixel scissor for the Axes display region.
    pub clip: [u32; 4],
    /// Changed objects only.
    pub changes: Vec<Scene3dChange>,
    /// Active identities in painter order; absent identities are released.
    pub active: &'a [u64],
    /// Shaped axis titles in display coordinates.
    pub labels: &'a [OverlayLabel],
}

mod frame;
mod residency;
