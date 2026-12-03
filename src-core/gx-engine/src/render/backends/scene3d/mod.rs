//! Resident multi-Artist 3D scene. Backend owns preparation, submission and output.
use crate::{
    render::{
        Mesh3dVertex, OffscreenRenderer, RenderError, Scatter3dPoint,
        primitives::{
            mesh3d::ResidentMesh,
            scatter3d::ResidentScatter,
            stroke::{
                LineTargetInfo,
                projected3d::{ProjectedStroke3d, Stroke3dPipeline, Stroke3dStyle},
            },
            text::resident::OverlayLabel,
        },
        projection3d::{ProjectionPipeline, ResidentSegments},
    },
    solve::camera3d::Camera3dRequest,
};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Complete replacement for one changed object. Unchanged objects need no payload.
pub enum Scene3dChange {
    /// Complete Figure-owned primitive; stable input identity reuses residency.
    Input {
        /// Scene-local identity.
        id: u64,
        /// Immutable source and style, shared with the Figure snapshot.
        input: Arc<crate::model::figure::scene_geometry::ScenePrimitive>,
    },
    /// Native axes intent. Unchanged geometry/style retain the existing object.
    Axes {
        /// Scene-local identity.
        id: u64,
        /// Fixed-corner segments and physical line width.
        input: Axes3dInput,
    },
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
        axes: Option<Arc<Axes3dInput>>,
    },
    Scatter(Box<ResidentScatter>),
    Mesh(ResidentMesh),
}

struct ResidentObject {
    resource: Object,
    input: Option<Arc<crate::model::figure::scene_geometry::ScenePrimitive>>,
}

struct SceneDelta {
    bytes: u64,
    replaced: Vec<u64>,
    previous: HashMap<u64, ResidentObject>,
    previous_size: [u32; 2],
}

/// Device-bound scene resources. Drop releases all geometry; no window ownership.
pub struct Scene3d {
    device: wgpu::Device,
    projection: ProjectionPipeline,
    stroke: Stroke3dPipeline,
    scatter: wgpu::RenderPipeline,
    mesh: wgpu::RenderPipeline,
    objects: HashMap<u64, ResidentObject>,
    size: [u32; 2],
    camera_stamp: Option<CameraStamp>,
}

#[derive(Clone, Copy, PartialEq)]
struct CameraStamp {
    request: Camera3dRequest,
    bounds: [[f64; 2]; 2],
    size: [u32; 2],
}

pub use crate::render::chart::figure::Scene3dReceipt;

fn error(e: impl std::fmt::Display) -> RenderError {
    RenderError::Figure(e.to_string())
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

mod axes;
pub use axes::Axes3dInput;
mod frame;
mod input;
mod participant;
mod pipelines;
mod residency;
pub(crate) use participant::Scene3dBatch;
pub(crate) use pipelines::ScenePipelines;

/// One native view participant. Labels are prepared once by the outer Figure;
/// this request's `frame.labels` must be empty. Distinct mutable borrows isolate
/// camera uniforms and projection/sort scratch across view instances.
pub struct Scene3dView<'a> {
    /// Retained resources, independent of painter position.
    pub scene: &'a mut Scene3d,
    /// Per-view camera, changed geometry and active painter list.
    pub frame: Scene3dFrame<'a>,
}
