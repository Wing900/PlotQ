//! Fill primitive candidate modules.
//!
//! The split mirrors the product's `render/primitives/<family>/` layout so the
//! integration patch can move a file at a time:
//!
//! | module | responsibility |
//! |---|---|
//! | [`request`] | request types, typed errors, support matrix |
//! | [`topology`] | normalisation, winding, self-intersection, band split |
//! | [`mesh`] | earcut / lyon arms and the fixed band template |
//! | [`precision`] | anchor-local `f32` encoding and the pixel budget |
//! | [`resources`] | resident buffers, revisions, prepare counters |
//! | [`pipeline`] | bind group layout, uniform ABI, render pipeline |
//! | [`encode`] | ordered pass encoding |

pub mod encode;
pub mod mesh;
pub mod pipeline;
pub mod precision;
pub mod request;
pub mod resources;
pub mod topology;

pub use encode::{DrawRoute, EncodeStats, FillDraw, encode_frame};
pub use mesh::{BandMesh, Mesh, band_from_samples, tessellate_earcut, tessellate_lyon};
pub use pipeline::{FillUniform, create_bind_group_layout, create_pipeline};
pub use precision::{Anchor, DEFAULT_BUDGET_PX, budget_error, check_budget, choose_anchor};
pub use request::{
    ClipRect, DisplayRect, FillArm, FillColor, FillError, FillView, Tessellator, srgb_to_linear,
};
pub use resources::{ExpansionMode, FillResources, FrameLook, PrepareStats, Revisions};
pub use topology::{
    BandRun, BandSplit, Topology, Winding, find_self_intersection, normalise, signed_area,
    split_band,
};
