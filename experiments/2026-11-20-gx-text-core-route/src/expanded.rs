//! prototype-expanded: the control arm that expands every glyph on the CPU.
//!
//! # Why this arm exists
//!
//! The product resident path already writes a 32-byte row per glyph with the
//! atlas rectangle baked in, so a fractional move rewrites every row. This arm
//! reproduces that shape in the experiment's own renderer, so the indirect arm
//! can be compared against the same uploader, the same atlas, the same target
//! and the same clip — a comparison of layout, not of plumbing.
//!
//! Both prototype arms share everything in [`super::shared`]; this module adds
//! only the per-frame expansion that the indirect arm removes.

use matplotlib_gx_core::text::{ShapedText, SubpixelBucket, TextService, TextStyle};

use crate::descriptors::{FamilyKey, FamilyHandle};
use crate::shared::{self, AtlasEntry, LabelGpu};

/// One expanded instance as the shader reads it: 32 bytes.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ExpandedInstance {
    /// Bitmap top-left relative to the label origin, GX `+Y` up.
    pub local: [f32; 2],
    /// Bitmap size in pixels.
    pub size: [f32; 2],
    /// Atlas top-left in pixels.
    pub uv: [f32; 2],
    /// Label slot.
    pub label: u32,
    pub _pad: u32,
}

const _: () = assert!(std::mem::size_of::<ExpandedInstance>() == 32);

/// Counters for one expanded frame, taken at the build entry.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ExpandedFrameStats {
    /// Instance rows this frame built. The expanded arm rebuilds every row of a
    /// changing frame, which is the cost the indirect arm is meant to remove.
    pub instance_rebuilds: u64,
    /// Instance bytes staged.
    pub instance_upload_bytes: u64,
    /// Label-uniform bytes staged.
    pub label_upload_bytes: u64,
    /// Mask bytes staged.
    pub mask_upload_bytes: u64,
    /// Upload calls this frame issued.
    pub upload_calls: u64,
    /// Glyph rows drawn.
    pub glyphs: u64,
    /// Labels in the frame.
    pub labels: u64,
}

/// One frame's expanded instance data, before it reaches a buffer.
#[derive(Debug, Clone, Default)]
pub struct ExpandedFrame {
    pub instances: Vec<ExpandedInstance>,
    pub labels: Vec<LabelGpu>,
    pub stats: ExpandedFrameStats,
}

/// Expand every glyph of every label into one 32-byte instance.
///
/// The bucket comes from `pen_x + glyph.x` binned by cosmic's own `SubpixelBin`,
/// which is what the product resident path does for a horizontal label. Reusing
/// that rule is what lets the two arms be compared at all.
pub fn expand(
    labels: &[(u32, &ShapedText, f64, f64, [u8; 4], Option<[f64; 4]>)],
    atlas: &mut shared::MaskAtlas,
    service: &mut TextService,
    style: TextStyle,
    target: (u32, u32),
) -> Result<ExpandedFrame, String> {
    let mut frame = ExpandedFrame::default();
    frame.stats.labels = labels.len() as u64;
    let font_size_px = style.physical_px() as f32;

    for (slot, shaped, pen_x, baseline_y, color, clip) in labels {
        // The product's label origin is the *line-box top*, not the baseline:
        // `glyph.y` in a shaped run is the baseline offset from that top (it
        // equals `metrics.ascent_px` for a single line). Passing the baseline
        // here put every bitmap one ascent too high, which the pixel comparison
        // showed as a uniform 11-pixel vertical shift.
        let box_top = shared::snap_gx_row(
            baseline_y - shaped.metrics.ascent_px,
            target.1,
        );
        frame
            .labels
            .push(LabelGpu::new(*pen_x, box_top, *color, *clip, target));
        for glyph in &shaped.glyphs {
            // Exactly the shader's expression: `fma(local_x, 1.0, origin.x)` in
            // f32. Summing in f64 and narrowing afterwards rounds differently at
            // bucket boundaries, so the two arms picked adjacent subpixel masks
            // for the same glyph and differed by antialiasing alone.
            let physical_x = (glyph.x as f32) * 1.0 + (*pen_x as f32);
            let (binned_integer, bucket) = shared::bin_of(physical_x);
            // The bitmap's mask depends on the bucket; the geometry does not.
            let family = FamilyKey::from_parts(
                service.face_id_of_glyph(glyph),
                glyph.glyph_id,
                font_size_px,
                style.weight,
                bucket,
                // A horizontal label rasterises through the Zero Y bucket, the
                // rule the product resident path documents and measures.
                SubpixelBucket::Zero,
                0,
            );
            let entry: AtlasEntry = atlas.ensure(&family, service)?;
            // Relative to the label origin so a whole-pixel pan changes only the
            // uniform: `world = pen_x + (binned_integer - pen_x + left)`. For a
            // subpixel move the integer does not change, so the row is stable too
            // — which is exactly what the expanded arm cannot exploit, since it
            // still rewrites every row it builds.
            // Exactly the product's own placement: `place_rotated(turn 0, ...)`
            // returns `(pen_x + left, glyph.y + top)`, where the `pen_x` the
            // resident path passes is the binned integer minus the label origin.
            // Truncating `glyph.y` here instead moved every bitmap one row, which
            // the pixel comparison showed as a whole-glyph offset.
            let local_x = (f64::from(binned_integer) - *pen_x + f64::from(entry.left)) as f32;
            let local_y = (glyph.y + f64::from(entry.top)) as f32;
            frame.instances.push(ExpandedInstance {
                local: [local_x, local_y],
                size: [entry.width as f32, entry.height as f32],
                uv: [entry.placement.x as f32, entry.placement.y as f32],
                label: *slot,
                _pad: 0,
            });
            frame.stats.glyphs += 1;
            frame.stats.instance_rebuilds += 1;
            frame.stats.instance_upload_bytes += 32;
        }
    }
    frame.stats.label_upload_bytes = frame.labels.len() as u64 * 48;
    frame.stats.mask_upload_bytes = atlas.take_mask_bytes_this_frame();
    Ok(frame)
}

/// Whether a label set changed in a way the expanded arm must rebuild.
///
/// The expanded arm rebuilds whenever anything changes: the atlas rectangle is
/// inside the instance, so a fractional pan changes every row.
pub fn needs_rebuild(previous: &[(u32, f64, f64, [u8; 4])], current: &[(u32, f64, f64, [u8; 4])]) -> bool {
    previous != current
}

/// Handle used by the expanded arm for a family it has placed.
///
/// The expanded arm does not read the handle (its instances carry the rectangle
/// directly); it is recorded so the two arms share one identity space.
pub fn handle_for(atlas: &shared::MaskAtlas, family: &FamilyKey) -> Option<FamilyHandle> {
    atlas.handle_of(family)
}
