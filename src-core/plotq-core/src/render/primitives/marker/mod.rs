//! Resident marker collections: one instanced draw per collection.
//!
//! [`MarkerScene`] owns the data coordinates, the shape, the size and the
//! style. [`MarkerRenderer`] owns the resident point, descriptor and uniform
//! buffers and the bind group that reads them. Neither creates a pass, submits
//! a queue, reads back pixels or maps a buffer; the backend hands both a
//! borrowed pass.
//!
//! # Static data stays resident
//!
//! A collection stores `f64` data coordinates and a stable data-space anchor.
//! The point buffer holds `point - anchor` as `f32`; the per-collection uniform
//! holds the anchor's display position and the scale. A pan, a zoom or a
//! resize rewrites the uniform and nothing else: the point buffer is uploaded
//! when the data changes and at no other time.
//!
//! # One plane per collection
//!
//! Every marker of one collection shares the painter depth the route assigned
//! to that collection, and the pass compares `LessEqual` with depth writes on.
//! A later collection therefore composites over an earlier one, and the markers
//! inside one collection composite in point order, which is the order Agg's
//! `draw_markers` blits them.
//!
//! # Support matrix
//!
//! | input | decision |
//! |---|---|
//! | `o`, `s`, `^` | supported |
//! | any other marker code | typed reject |
//! | `s >= 0` finite | supported; `s == 0` draws nothing |
//! | non-finite position | typed reject |
//! | rectangle clip | supported (scissor) |
//! | anchor-local error above 0.01 px | typed reject |

pub mod attributes;
pub mod descriptor;
pub mod error;
mod glyph;
pub use glyph::GlyphPath;
pub mod pipeline;
pub mod precision;
pub mod resources;
pub mod scene;
pub mod shape;
pub mod style;

pub use attributes::MarkerPointStyle;
pub use descriptor::{
    CollectionUniform, INSTANCE_STRIDE_BYTES, InstanceDescriptor, UNIFORM_STRIDE_BYTES,
};
pub use error::MarkerError;
pub use precision::{
    Anchor, DEFAULT_BUDGET_PX, F32_RELATIVE_ERROR, budget_error, check_budget, check_size_budget,
    choose_anchor, encode_local, size_error, size_px,
};
pub use resources::{AA_PX, MIN_BUFFER_BYTES, MarkerRenderer, MarkerStats, RESIDENT_CACHE_LIMIT};
pub use scene::{MarkerDraw, MarkerGeometry, MarkerHandle, MarkerScene};
pub use shape::{CIRCLE_SAGITTA_PX, QUAD_CORNERS, QuadTemplate, circle_sagitta_px, quad_template};
pub use style::{MarkerColor, MarkerShape, MarkerStyle, srgb_to_linear};
