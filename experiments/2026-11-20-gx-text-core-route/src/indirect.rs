//! prototype-indirect: 16-byte static instances and a descriptor table.
//!
//! # What changes relative to the expanded arm
//!
//! The instance drops the atlas rectangle and keeps only the glyph's local
//! position. The rectangle moves into a per-family descriptor table indexed by
//! the subpixel phase the **shader** computes, so:
//!
//! * a move — whole pixel or one eighth — rewrites label uniforms and no
//!   instance row at all;
//! * a colour change rewrites label uniforms and no instance row;
//! * a content change rewrites only the changed labels' rows.
//!
//! # Where the work goes
//!
//! The CPU still builds every row of a new frame. What it no longer does is
//! *decide the bucket*: the descriptor table holds all four X phases for a family
//! and the shader picks one from the position it computes. That is the whole
//! point of the layout, and it is why B3 must show zero instance rebuilds in the
//! steady state.
//!
//! # Supported scope, stated up front
//!
//! The 16-byte row carries no font size, no offset and no scale, so it is only
//! promised for axis-aligned text whose layout is already normalized at scale 1.
//! A wider domain needs the extended layout, which this module also builds and
//! measures as a diagnostic arm — never as a silent replacement.

use std::collections::HashMap;

use matplotlib_gx_core::text::{ShapedText, SubpixelBucket, TextService, TextStyle};

use crate::descriptors::{
    FamilyHandle, FamilyKey, FamilyMeta, GlyphVariantDesc, PhaseMode, StaticGlyphInstance,
};
use crate::shared::{self, AtlasEntry, LabelGpu};

/// One frame's indirect data, before it reaches a buffer.
#[derive(Debug, Clone, Default)]
pub struct IndirectFrame {
    /// 16 bytes per glyph.
    pub instances: Vec<StaticGlyphInstance>,
    /// 48 bytes per label.
    pub labels: Vec<LabelGpu>,
    /// 32 bytes per family phase.
    pub descriptors: Vec<GlyphVariantDesc>,
    /// 16 bytes per family slot.
    pub metas: Vec<FamilyMeta>,
    pub stats: IndirectFrameStats,
}

/// Counters for one indirect frame, taken at the build entry.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct IndirectFrameStats {
    /// Instance rows whose bytes this frame had to build.
    ///
    /// Counted where the rows are written, not inferred from the upload: a frame
    /// that built every row and then skipped the upload would still be CPU work.
    pub instance_rebuilds: u64,
    /// Instance bytes staged.
    pub instance_upload_bytes: u64,
    /// Label-uniform bytes staged.
    pub label_upload_bytes: u64,
    /// Descriptor bytes staged.
    pub descriptor_upload_bytes: u64,
    /// Mask bytes staged.
    pub mask_upload_bytes: u64,
    pub upload_calls: u64,
    pub glyphs: u64,
    pub labels: u64,
    /// Distinct families this frame referenced.
    pub unique_families: u64,
}

/// The layout an arm builds. Fixed per arm, never switched mid-run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    /// The 16-byte row from the task's fixed layout.
    Compact,
    /// The extended row: font size, offsets and scale travel per glyph.
    ///
    /// Built as a diagnostic only. It exists because the compact row loses the
    /// information the general `LayoutGlyph` carries, and reporting that loss
    /// needs the alternative's size and cost.
    Extended,
}

/// Bytes of an extended instance: compact plus the fields the compact row drops.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ExtendedGlyphInstance {
    pub local_x: f32,
    pub local_y: f32,
    pub family_handle: u32,
    pub label_slot: u32,
    /// Physical font size in pixels.
    pub font_size_px: f32,
    /// Layout x offset, in em units.
    pub x_offset: f32,
    /// Layout y offset, in em units.
    pub y_offset: f32,
    /// Layout scale.
    pub scale: f32,
}

const _: () = assert!(std::mem::size_of::<StaticGlyphInstance>() == 16);
const _: () = assert!(std::mem::size_of::<ExtendedGlyphInstance>() == 32);

/// One glyph of one label as the builder sees it.
#[derive(Debug, Clone, Copy)]
pub struct GlyphInput {
    /// Local pen origin inside the label, horizontal.
    pub x: f64,
    /// Vertical offset from the label baseline.
    pub y: f64,
    /// The bucket the shaped layout recorded for this glyph, for diagnostics.
    pub shaped_bucket: SubpixelBucket,
}

/// Build one frame of static instances.
///
/// The instances carry the glyph's **local layout position**, not its screen
/// position and not its atlas rectangle. Nothing here depends on the frame
/// number, which is why a move cannot change any row.
pub fn build_static(
    labels: &[(u32, &ShapedText, f64, f64, [u8; 4], Option<[f64; 4]>)],
    atlas: &mut shared::MaskAtlas,
    service: &mut TextService,
    style: TextStyle,
    mode: PhaseMode,
    target: (u32, u32),
) -> Result<IndirectFrame, String> {
    let mut frame = IndirectFrame::default();
    frame.stats.labels = labels.len() as u64;

    // One descriptor row per family per phase, so the shader can pick any of
    // them without a second CPU pass.
    // Two different identities, kept apart on purpose:
    //
    // - the *atlas* key includes the subpixel buckets, because the bucket decides
    //   which bitmap is rasterised,
    // - the *descriptor slot* must not include them, because one slot holds one
    //   row per phase and the shader picks the row.
    //
    // Using the atlas key as the slot (as this builder first did) gave every
    // (glyph, phase) its own slot, so `slot * phases + phase` indexed past the
    // rows that were actually written and the shader read an empty descriptor.
    let mut slot_of_glyph: HashMap<(u16, u32, u8), u32> = HashMap::new();
    let mut rows: Vec<(u32, u32, GlyphVariantDesc)> = Vec::new();
    let mut atlas_generation = 0u32;
    let font_size_px = style.physical_px() as f32;

    for (label_slot, shaped, pen_x, baseline_y, color, clip) in labels {
        frame
            .labels
            // Line-box top, matching the product's origin convention; see the
            // matching note in `expanded`.
            .push(LabelGpu::new(
                *pen_x,
                shared::snap_gx_row(baseline_y - shaped.metrics.ascent_px, target.1),
                *color,
                *clip,
                target,
            ));
        for glyph in &shaped.glyphs {
            // The instance keeps only the local layout position. This is the sum
            // the shader re-derives per frame.
            frame.instances.push(StaticGlyphInstance {
                local_x: glyph.x as f32,
                local_y: glyph.y as f32,
                family_handle: 0,
                label_slot: *label_slot,
            });
            frame.stats.glyphs += 1;

            let face = service.face_id_of_glyph(glyph);
            let glyph_slot = {
                let key = (glyph.glyph_id, font_size_px.to_bits(), style.weight as u8);
                let next = slot_of_glyph.len() as u32;
                *slot_of_glyph.entry(key).or_insert(next)
            };

            // Every phase of this family must be resident for the shader to be
            // able to pick one. The phase set follows the mode.
            for (x_bucket, y_bucket) in phase_set(mode) {
                let family =
                    FamilyKey::from_parts(face, glyph.glyph_id, font_size_px, style.weight, x_bucket, y_bucket, 0);
                let entry: AtlasEntry = atlas.ensure(&family, service)?;
                atlas_generation = atlas.generation;
                let phase = mode
                    .phase(bucket_index(x_bucket), bucket_index(y_bucket))
                    .map_err(|error| format!("phase: {error}"))?;
                rows.push((
                    glyph_slot,
                    phase,
                    GlyphVariantDesc {
                        atlas_xy: [entry.placement.x, entry.placement.y],
                        size: [entry.width, entry.height],
                        bearing: [entry.left, entry.top],
                        slot_generation: atlas.generation,
                        flags: if entry.width == 0 || entry.height == 0 {
                            GlyphVariantDesc::FLAG_VALID | GlyphVariantDesc::FLAG_BLANK
                        } else {
                            GlyphVariantDesc::FLAG_VALID
                        },
                    },
                ));
            }

            if let Some(last) = frame.instances.last_mut() {
                last.family_handle = FamilyHandle::new(glyph_slot, atlas_generation)
                    .map_err(|error| format!("family handle: {error}"))?
                    .raw();
            }
            frame.stats.instance_rebuilds += 1;
        }
    }

    // Materialise the descriptor table: slot-major, phase-minor, with metas that
    // describe which phases exist.
    let slot_count = slot_of_glyph.len();
    let phase_count = mode.phases() as usize;
    frame.descriptors = vec![GlyphVariantDesc::empty(); slot_count * phase_count];
    frame.metas = vec![FamilyMeta::default(); slot_count];
    for (slot, phase, desc) in rows {
        let index = slot as usize * phase_count + phase as usize;
        if index < frame.descriptors.len() {
            frame.descriptors[index] = desc;
        }
        if (slot as usize) < frame.metas.len() {
            frame.metas[slot as usize].family_generation =
                FamilyHandle::new(slot, atlas_generation)
                    .map_err(|error| format!("family generation: {error}"))?
                    .generation();
            frame.metas[slot as usize].atlas_generation = atlas_generation;
            frame.metas[slot as usize].valid_bucket_mask |= 1u32 << phase;
        }
    }

    Ok(frame)
}

/// Bytes a compact instance row costs.
pub const fn compact_instance_bytes() -> u64 {
    16
}

/// Bytes an extended instance row costs.
pub const fn extended_instance_bytes() -> u64 {
    32
}

/// The bucket phases a mode requires.
pub fn phase_set(mode: PhaseMode) -> Vec<(SubpixelBucket, SubpixelBucket)> {
    let buckets = [
        SubpixelBucket::Zero,
        SubpixelBucket::Quarter,
        SubpixelBucket::Half,
        SubpixelBucket::ThreeQuarter,
    ];
    match mode {
        PhaseMode::Single => vec![(SubpixelBucket::Zero, SubpixelBucket::Zero)],
        PhaseMode::FourX => buckets
            .iter()
            .map(|bucket| (*bucket, SubpixelBucket::Zero))
            .collect(),
        PhaseMode::SixteenXy => buckets
            .iter()
            .flat_map(|x| buckets.iter().map(move |y| (*x, *y)))
            .collect(),
    }
}

/// Index of a bucket, in the shader's encoding.
pub fn bucket_index(bucket: SubpixelBucket) -> u32 {
    match bucket {
        SubpixelBucket::Zero => 0,
        SubpixelBucket::Quarter => 1,
        SubpixelBucket::Half => 2,
        SubpixelBucket::ThreeQuarter => 3,
    }
}

/// What the compact row loses, so the report can state the boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LossyInput {
    FontSize,
    XOffset,
    YOffset,
    Scale,
}

/// Whether a glyph's inputs are inside the compact row's promise.
///
/// The check is a statement about information the row does not carry, not about
/// whether a particular frame happened to look right.
pub fn compact_scope_violations(
    font_size_px: f32,
    x_offset: f32,
    y_offset: f32,
    scale: f32,
) -> Vec<LossyInput> {
    let mut out = Vec::new();
    if x_offset != 0.0 {
        out.push(LossyInput::XOffset);
    }
    if y_offset != 0.0 {
        out.push(LossyInput::YOffset);
    }
    if scale != 1.0 {
        out.push(LossyInput::Scale);
    }
    // Font size is carried by the family key, so it is not lost as long as the
    // family is keyed on it — which `FamilyKey` is.
    let _ = font_size_px;
    out
}
pub fn run_suite(_run_id: &str, _fingerprint: &str, _out: &std::path::Path, _repo_root: &std::path::Path) -> crate::suite::StageResult {
    crate::suite::StageResult::blocked("indirect", "skeleton", "not implemented yet")
}
