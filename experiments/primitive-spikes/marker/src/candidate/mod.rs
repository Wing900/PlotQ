//! Marker primitive candidate modules.
//!
//! The split mirrors the product's `render/primitives/<family>/` layout so the
//! integration patch can move a file at a time:
//!
//! | module | responsibility |
//! |---|---|
//! | [`request`] | request types, typed errors, support matrix, colour |
//! | [`shape`] | per-shape distance functions and the mesh/quad templates |
//! | [`precision`] | anchor-local `f32` encoding and the pixel budget |
//! | [`streams`] | position/size/colour/rank streams and revision compare |
//! | [`resources`] | resident instance buffer, bind group, residency ledger |
//! | [`pipeline`] | bind group layout, descriptor ABI, render pipelines |
//! | [`encode`] | ordered pass encoding and the M2 read-path switch |

pub mod encode;
pub mod pipeline;
pub mod precision;
pub mod request;
pub mod resources;
pub mod shape;
pub mod streams;

pub use encode::{EncodeStats, MarkerDraw, encode_frame, instance_bytes};
pub use pipeline::{
    COLOR_FORMAT, DEPTH_FORMAT, INSTANCE_STRIDE_BYTES, InstanceDescriptor, MarkerUniform, RANK_CAP,
    SAMPLE_COUNT, UNIFORM_STRIDE_BYTES, create_bind_group_layout, create_mesh_pipeline,
    create_sdf_pipeline, create_vertex_buffer_pipeline, instance_vertex_layout,
};
pub use precision::{Anchor, DEFAULT_BUDGET_PX, check_budget, choose_anchor, size_px};
pub use request::{
    ClipRect, MarkerArm, MarkerColor, MarkerError, MarkerShape, MarkerStyle, MarkerView, ReadPath,
    srgb_to_linear,
};
pub use resources::{InstanceResources, PrepareStats, Revisions, capacity_for};
pub use shape::{
    CIRCLE_SAGITTA_PX, MAX_CIRCLE_SEGMENTS, MIN_CIRCLE_SEGMENTS, MeshTemplate, MeshVertex,
    QuadTemplate, circle_area_error, circle_sagitta_px, circle_segments_for, mesh_template,
    quad_template, segment_circle, signed_distance,
};
pub use streams::{
    COLOR_STRIDE_BYTES, MarkerStreams, POSITION_STRIDE_BYTES, RANK_STRIDE_BYTES, SIZE_STRIDE_BYTES,
    StreamRevisions, StreamStats,
};
