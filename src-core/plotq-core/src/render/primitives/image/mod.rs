//! Resident image primitive: nearest RGBA8 and R32Float scalar with GPU
//! normalize and a discrete LUT.
//!
//! The primitive owns CPU preparation, resident textures and WGSL encoding. It
//! encodes into a pass a backend hands it; it never creates a surface, never
//! submits a queue, never reads back pixels and never maps a buffer. Shared
//! frame facilities (the upload transaction, counters, the target contract)
//! come from [`crate::render::core`].
//!
//! # Supported surface
//!
//! * nearest sampling at target pixel centres, matching the locked 3.11.2 Agg
//!   rule `ceil((p + 0.5) * src / dst) - 1`;
//! * caller-supplied premultiplied encoded RGBA8, uploaded verbatim;
//! * `R32Float` scalar data normalized on the GPU through a discrete LUT with
//!   under, over and bad sentinels, including NaN and `+/-Inf`;
//! * upper and lower origin, reversed extents, sub-rect quads and rectangular
//!   clips;
//! * same-size data updates, dirty rectangles, dimension and format changes,
//!   and a LUT with its own lifetime.
//!
//! Bilinear, mipmaps, virtual textures and atlases are out of scope. A request
//! for bilinear is a typed reject, never a nearest draw that reports success.

mod clip;
mod colors;
mod dirty_rect;
mod error;
mod geometry;
mod pipeline;
mod precision;
mod prepare;
mod request;
mod resident;
mod resources;
mod scene;

pub use clip::{ImageClips, resolve_image_clips};
pub use colors::{
    LUT_EXTRA_BINS, LUT_MAX_BINS, LUT_MIN_BINS, LutSpec, NormParams, color_of, quantize,
};
pub use dirty_rect::{PlannedUpload, merge_rects, padded_row_bytes, plan_uploads};
pub use error::ImageError;
pub use pipeline::{
    ShaderParams, TexelMode, build_params, create_bind_layout, create_pipeline_for_target,
    params_bytes,
};
pub use precision::{COLOR_TOLERANCE_8BIT, f32_norm_index_error};
pub use prepare::{ImageRenderer, ImageStats};
pub use request::{DataPath, ImageRequest, InterpMode, OrderedExtent, Origin, TexelRect};
pub use resources::{Generation, ImageResident};
pub use scene::{ImageData, ImageDraw, ImageHandle, ImageScene, ImageStyle};
