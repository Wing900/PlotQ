//! Dirty-rect planning: merge, packing counters and upload byte accounting.
//!
//! Owns the policy for how dirty texel regions become `write_texture`
//! operations. Two arms are distinguished so I2 can compare them on equal
//! data: `PerRect` issues one upload per dirty rect, `Merged` first merges
//! overlapping/adjacent rects and issues fewer, larger writes.

use super::request::TexelRect;

/// Dirty-upload strategy arm.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DirtyPolicy {
    /// One `write_texture` per dirty rect, no merging.
    PerRect,
    /// Merge overlapping or touching rects first, then one write per group.
    Merged,
}

/// A planned upload region with the byte accounting after row packing.
///
/// The driver always packs rows contiguously (no pitch padding needed:
/// verified `Queue::write_texture` accepts arbitrary `bytes_per_row`), so
/// upload bytes equal texels times four and *no* row padding is added. The
/// staging-buffer arm (`copy_buffer_to_texture`) instead pads rows upward to
/// 256 bytes per row and reports that larger figure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlannedUpload {
    /// Texture region.
    pub rect: TexelRect,
    /// Packed bytes this operation will hand to the queue or encoder.
    pub bytes: u64,
}

/// Merge rects that overlap or touch; result is sorted, non-overlapping.
pub fn merge_rects(rects: &[TexelRect]) -> Vec<TexelRect> {
    let mut sorted: Vec<TexelRect> = rects.iter().copied().filter(|r| !r.is_empty()).collect();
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
    if out.len() != rects.iter().filter(|r| !r.is_empty()).count() {
        let again = merge_rects(&out);
        if again != out {
            return again;
        }
    }
    out
}

/// Whether two rects overlap or are flush along an edge/corner.
///
/// Ranges are `[min, max]`: half-open rectangles `[x0, x1)` overlap when
/// `b.x0 <= a.x1 && a.x0 <= b.x1`, and flush adjacency (`[0,4)` meets
/// `[4,8)`) counts as touching so merged uploads cover both.
fn overlaps_or_touches(a: &TexelRect, b: &TexelRect) -> bool {
    let x = b.x0 <= a.x1 && a.x0 <= b.x1;
    let y = b.y0 <= a.y1 && a.y0 <= b.y1;
    x && y
}

/// Plan uploads under a policy.
pub fn plan_uploads(
    rects: &[TexelRect],
    rows: u32,
    cols: u32,
    policy: DirtyPolicy,
    texel_bytes: u32,
) -> Vec<PlannedUpload> {
    let list: Vec<TexelRect> = match policy {
        DirtyPolicy::PerRect => rects.iter().copied().filter(|r| !r.is_empty()).collect(),
        DirtyPolicy::Merged => merge_rects(rects),
    };
    let mut out = Vec::with_capacity(list.len());
    for mut r in list {
        r.clamp_to(rows, cols);
        if r.is_empty() {
            continue;
        }
        let bytes = u64::from(r.width()) * u64::from(r.height()) * u64::from(texel_bytes);
        out.push(PlannedUpload { rect: r, bytes });
    }
    out
}

/// Row bytes needed when a staging buffer pads each row to 256 bytes.
pub fn padded_row_bytes(width_texels: u32, texel_bytes: u32) -> u64 {
    let raw = u64::from(width_texels) * u64::from(texel_bytes);
    raw.div_ceil(256) * 256
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(x0: u32, y0: u32, x1: u32, y1: u32) -> TexelRect {
        TexelRect { x0, y0, x1, y1 }
    }

    #[test]
    fn merge_overlapping() {
        let rects = [r(0, 0, 4, 4), r(3, 3, 8, 8)];
        let merged = merge_rects(&rects);
        assert_eq!(merged, vec![r(0, 0, 8, 8)]);
    }

    #[test]
    fn merge_adjacent_diagonal_tiles() {
        // Four touching quadrant tiles collapse to the full square.
        let rects = [r(0, 0, 4, 4), r(4, 0, 8, 4), r(0, 4, 4, 8), r(4, 4, 8, 8)];
        let merged = merge_rects(&rects);
        assert_eq!(merged, vec![r(0, 0, 8, 8)]);
    }

    #[test]
    fn keeps_disjoint() {
        let rects = [r(0, 0, 2, 2), r(0, 6, 2, 8)];
        assert_eq!(merge_rects(&rects).len(), 2);
    }

    #[test]
    fn per_rect_policy_counts_each() {
        let rects = [r(0, 0, 4, 4), r(3, 3, 8, 8)];
        let plan = plan_uploads(&rects, 8, 8, DirtyPolicy::PerRect, 4);
        assert_eq!(plan.len(), 2);
        assert_eq!(plan[0].bytes, 4 * 4 * 4);
    }

    #[test]
    fn merged_policy_reduces_calls() {
        let rects = [r(0, 0, 4, 4), r(3, 3, 8, 8), r(0, 0, 1, 1)];
        let per = plan_uploads(&rects, 8, 8, DirtyPolicy::PerRect, 4);
        let merged = plan_uploads(&rects, 8, 8, DirtyPolicy::Merged, 4);
        assert_eq!(per.len(), 3);
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].bytes, 8 * 8 * 4);
    }

    #[test]
    fn one_pixel_wide_band() {
        // 1px wide, full-height dirty column: 1280B/row-like cases are the
        // staging arm; here bytes stay packed.
        let rects = [r(1279, 0, 1280, 1024)];
        let plan = plan_uploads(&rects, 1024, 1280, DirtyPolicy::PerRect, 4);
        assert_eq!(plan.len(), 1);
        assert_eq!(plan[0].bytes, 1024 * 4);
        // Staging arm must pad one texel row to 256 bytes.
        assert_eq!(padded_row_bytes(1, 4), 256);
        assert_eq!(padded_row_bytes(64, 4), 256);
        assert_eq!(padded_row_bytes(65, 4), 512);
    }

    #[test]
    fn clamps_out_of_bounds_input() {
        let rects = [r(100, 100, 300, 300)];
        let plan = plan_uploads(&rects, 64, 64, DirtyPolicy::PerRect, 4);
        // Entirely outside collapses to empty and emits nothing.
        assert!(plan.is_empty());
    }
}
