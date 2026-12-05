//! Dirty-rect planning, merge and upload byte accounting.
//!
//! A dirty rectangle becomes one texture operation. Overlapping or touching
//! rectangles merge first, so a frame that dirties four adjacent tiles stages
//! one region instead of four. The merge is order-preserving: the result is
//! sorted and non-overlapping, and every byte a merge pulled in between two
//! dirty windows is counted, because that is what the upload actually costs.

use super::request::TexelRect;

/// Row pitch a `copy_buffer_to_texture` needs for `width` texels.
pub fn padded_row_bytes(width: u32, texel_bytes: u32) -> u64 {
    let raw = u64::from(width) * u64::from(texel_bytes);
    raw.div_ceil(256) * 256
}

/// A planned upload region with its packed byte count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlannedUpload {
    /// Texture region.
    pub rect: TexelRect,
    /// Packed bytes this operation hands to the collector, no row padding.
    pub bytes: u64,
}

/// Merge rects that overlap or touch; the result is sorted and non-overlapping.
pub fn merge_rects(rects: &[TexelRect]) -> Vec<TexelRect> {
    let mut sorted: Vec<TexelRect> = rects.iter().copied().filter(|r| !r.is_empty()).collect();
    let live = sorted.len();
    sorted.sort_by_key(|r| (r.y0, r.x0, r.y1, r.x1));
    let mut out: Vec<TexelRect> = Vec::with_capacity(sorted.len());
    for r in sorted {
        let mut merged = false;
        for acc in &mut out {
            if overlaps_or_touches(acc, &r) {
                *acc = TexelRect {
                    x0: acc.x0.min(r.x0),
                    y0: acc.y0.min(r.y0),
                    x1: acc.x1.max(r.x1),
                    y1: acc.y1.max(r.y1),
                };
                merged = true;
                break;
            }
        }
        if !merged {
            out.push(r);
        }
    }
    // Merging can create new adjacencies; repeat until stable.
    if out.len() != live {
        let again = merge_rects(&out);
        if again != out {
            return again;
        }
    }
    out
}

/// Whether two rects overlap or are flush along an edge or corner.
///
/// Ranges are half-open: `[0,4)` meets `[4,8)` and both are covered by one
/// merged upload.
fn overlaps_or_touches(a: &TexelRect, b: &TexelRect) -> bool {
    let x = b.x0 <= a.x1 && a.x0 <= b.x1;
    let y = b.y0 <= a.y1 && a.y0 <= b.y1;
    x && y
}

/// Plan the uploads for one frame, merging and clamping first.
pub fn plan_uploads(
    rects: &[TexelRect],
    rows: u32,
    cols: u32,
    texel_bytes: u32,
) -> Vec<PlannedUpload> {
    let merged = merge_rects(rects);
    let mut out = Vec::with_capacity(merged.len());
    for mut rect in merged {
        rect.clamp_to(rows, cols);
        if rect.is_empty() {
            continue;
        }
        let bytes = u64::from(rect.width()) * u64::from(rect.height()) * u64::from(texel_bytes);
        out.push(PlannedUpload { rect, bytes });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(x0: u32, y0: u32, x1: u32, y1: u32) -> TexelRect {
        TexelRect { x0, y0, x1, y1 }
    }

    #[test]
    fn overlapping_rects_merge() {
        assert_eq!(
            merge_rects(&[r(0, 0, 4, 4), r(3, 3, 8, 8)]),
            vec![r(0, 0, 8, 8)]
        );
    }

    #[test]
    fn adjacent_quadrants_merge_to_the_square() {
        let rects = [r(0, 0, 4, 4), r(4, 0, 8, 4), r(0, 4, 4, 8), r(4, 4, 8, 8)];
        assert_eq!(merge_rects(&rects), vec![r(0, 0, 8, 8)]);
    }

    #[test]
    fn disjoint_rects_stay_separate() {
        assert_eq!(merge_rects(&[r(0, 0, 2, 2), r(0, 6, 2, 8)]).len(), 2);
    }

    #[test]
    fn merged_plan_counts_the_whole_region_once() {
        let rects = [r(0, 0, 4, 4), r(3, 3, 8, 8), r(0, 0, 1, 1)];
        let plan = plan_uploads(&rects, 8, 8, 4);
        assert_eq!(plan.len(), 1);
        assert_eq!(plan[0].bytes, 8 * 8 * 4);
    }

    #[test]
    fn one_pixel_column_pads_to_one_aligned_row() {
        let plan = plan_uploads(&[r(1279, 0, 1280, 1024)], 1024, 1280, 4);
        assert_eq!(plan.len(), 1);
        assert_eq!(plan[0].bytes, 1024 * 4);
        assert_eq!(padded_row_bytes(1, 4), 256);
        assert_eq!(padded_row_bytes(64, 4), 256);
        assert_eq!(padded_row_bytes(65, 4), 512);
    }

    #[test]
    fn out_of_bounds_rects_are_clamped_away() {
        assert!(plan_uploads(&[r(100, 100, 300, 300)], 64, 64, 4).is_empty());
        let plan = plan_uploads(&[r(60, 60, 300, 300)], 64, 64, 4);
        assert_eq!(plan[0].rect, r(60, 60, 64, 64));
    }
}
