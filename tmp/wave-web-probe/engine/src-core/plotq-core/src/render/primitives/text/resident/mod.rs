//! Resident text rendering: reusable glyph variants, local layouts and label
//! transforms. Atlas residency and descriptor versions own bitmap resources;
//! the store tracks label changes; the coordinator stages through FrameUploads.
//!
//! Horizontal motion with f32-exact local layouts selects its X phase in the vertex shader. The
//! same descriptor/instance pipeline also draws the CPU-positioned compatibility
//! path for rotations and layouts outside the shader's supported coordinate range.
//!
//! Painter order is independent of allocation order. Every submission pins its
//! own dependency set, and abort invalidates the device mirror before reuse.

mod atlas;
mod descriptor;
mod encode;
#[cfg(feature = "gpu")]
mod gpu;
mod key;
mod mask_upload;
mod overlay;
mod pack;
mod receipt;
mod rotate;
mod store;

pub use crate::render::core::memory::upload::{FlushBlock, FlushOutcome, PoolBudget};
pub use atlas::{AtlasError, AtlasSlot, AtlasStats, InFlightBatch, ResidentAtlas};
pub use encode::{
    Chunk, DirtyRange, EncodeError, GlyphInstance, INSTANCE_BYTES, InstanceArena,
    LABEL_UNIFORM_BYTES, LabelUniformGpu, MIN_CHUNK, ORDER_BYTES, OrderTable, coalesce, covered,
    plan_uploads, quarter_sin_cos,
};
#[cfg(feature = "gpu")]
pub use gpu::{
    GpuError, INSTANCE_ATTRIBUTES, MASK_FORMAT, MaskUpload, OverlayBindings, ResidentGpu,
    create_pipeline, instance_layout, label_layout, mask_layout, mask_sampler, params_layout,
};
pub use key::{ResidentGlyph, ResidentGlyphKey, ResidentGlyphRef};
pub use overlay::{
    FrameState, OverlayError, OverlayLabel, OverlayStats, ResidentText,
    pen_origin_matches_reference,
};
pub use pack::{PackError, Placement, ShelfPacker};
pub use receipt::ResidentFrameReceipt;
pub use rotate::{place_rotated, rotate_mask};
pub use store::{
    LabelEntry, LabelRequest, LabelUniform, ResidentStore, StoreError, StoreStats, StoreUpdate,
    glyph_ref,
};
