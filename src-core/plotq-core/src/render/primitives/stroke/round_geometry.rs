//! CPU-side layout for the Round cap and join virtual vertex spaces.
//!
//! The two WGSL entry points decode `vertex_index` with different strides:
//! - cap: one full disc uses `3 * arc_segments` vertices;
//! - join: one exterior arc plus the interior triangle uses
//!   `3 * ceil(arc_segments / 2) + 3` vertices.
//!
//! These functions are the single CPU source of truth for draw ranges and
//! resource statistics. Keeping them separate prevents the cap range from
//! accidentally including the join inner triangle's three vertices.

use std::ops::Range;

use super::LineError;

/// Vertices per fan sector (center, arc point, next arc point).
pub(crate) const CAP_VERTICES_PER_SECTOR: u32 = 3;

/// Extra vertices for the Round interior join triangle.
pub(crate) const JOIN_INNER_VERTICES: u32 = 3;

/// Smallest number of fan sectors used for one Round disc.
pub(crate) const MIN_ARC_SEGMENTS: u32 = 8;

/// Largest number of fan sectors used for one Round disc.
pub(crate) const MAX_ARC_SEGMENTS: u32 = 32;

/// Target maximum chord sagitta for a Round disc, in physical pixels.
pub(crate) const ARC_SAGITTA_PX: f64 = 0.2;

/// Number of sectors for one exterior join arc.
///
/// The full-disc cap keeps `arc_segments` sectors over 2*pi. An interior join
/// sweeps at most pi, so half the sectors preserve the same angular step and
/// chord sagitta while reducing submitted vertices.
pub(crate) fn join_arc_segments(arc_segments: u32) -> u32 {
    arc_segments.div_ceil(2)
}

/// Virtual vertex stride of one cap disc.
pub(crate) fn cap_vertex_stride(arc_segments: u32) -> u64 {
    u64::from(CAP_VERTICES_PER_SECTOR) * u64::from(arc_segments)
}

/// Virtual vertex stride of one interior join.
pub(crate) fn join_vertex_stride(arc_segments: u32) -> u64 {
    u64::from(CAP_VERTICES_PER_SECTOR) * u64::from(join_arc_segments(arc_segments))
        + u64::from(JOIN_INNER_VERTICES)
}

/// Draw range for the full-disc cap at one compact point index.
///
/// The cap shader decodes `node = vertex_index / (3 * arc_segments)`. The
/// returned range therefore contains exactly that node's disc and no vertex
/// from the next node.
pub(crate) fn cap_vertex_range(node: u32, arc_segments: u32) -> Result<Range<u32>, LineError> {
    let end = node.checked_add(1).ok_or(LineError::LimitExceeded {
        resource: "round cap nodes",
        required: u64::from(node) + 1,
        limit: u64::from(u32::MAX),
    })?;
    node_range(
        node,
        end,
        cap_vertex_stride(arc_segments),
        "round cap vertices",
    )
}

/// Draw range for a contiguous set of interior join nodes.
///
/// The join shader decodes
/// `node = vertex_index / (3 * ceil(arc_segments / 2) + 3)`. The range covers
/// nodes `start..end`, so callers pass the first and one-past-last internal
/// point indices.
pub(crate) fn join_vertex_range(
    start: u32,
    end: u32,
    arc_segments: u32,
) -> Result<Range<u32>, LineError> {
    node_range(
        start,
        end,
        join_vertex_stride(arc_segments),
        "round join vertices",
    )
}

/// Chord sagitta of a regular `arc_segments`-sector disc.
#[cfg(test)]
pub(crate) fn arc_sagitta_px(half_width_px: f64, arc_segments: u32) -> f64 {
    half_width_px * (1.0 - (std::f64::consts::PI / f64::from(arc_segments)).cos())
}

fn node_range(
    start: u32,
    end: u32,
    stride: u64,
    resource: &'static str,
) -> Result<Range<u32>, LineError> {
    if end <= start || stride == 0 {
        return Err(LineError::InvalidConfiguration { name: "run range" });
    }
    let start = u64::from(start)
        .checked_mul(stride)
        .ok_or(LineError::LimitExceeded {
            resource,
            required: u64::MAX,
            limit: u64::from(u32::MAX),
        })?;
    let end = u64::from(end)
        .checked_mul(stride)
        .ok_or(LineError::LimitExceeded {
            resource,
            required: u64::MAX,
            limit: u64::from(u32::MAX),
        })?;
    let start = u32::try_from(start).map_err(|_| LineError::LimitExceeded {
        resource,
        required: start,
        limit: u64::from(u32::MAX),
    })?;
    let end = u32::try_from(end).map_err(|_| LineError::LimitExceeded {
        resource,
        required: end,
        limit: u64::from(u32::MAX),
    })?;
    Ok(start..end)
}

/// Choose the Round fan sector count for a physical half-width.
///
/// The chord sagitta of a regular `N`-sector polygon is
/// `h * (1 - cos(pi / N))`. The target keeps that error at or below
/// [`ARC_SAGITTA_PX`] while bounding the per-disc vertex cost.
pub(crate) fn arc_segments_for_half_width(half_width_px: f64) -> Result<u32, LineError> {
    if !half_width_px.is_finite() || half_width_px <= 0.0 {
        return Err(LineError::InvalidConfiguration { name: "half_width" });
    }
    if half_width_px <= ARC_SAGITTA_PX {
        return Ok(MIN_ARC_SEGMENTS);
    }
    let ratio = 1.0 - ARC_SAGITTA_PX / half_width_px;
    let sectors = (std::f64::consts::PI / ratio.acos()).ceil();
    let sectors = if sectors.is_finite() {
        sectors.clamp(f64::from(MIN_ARC_SEGMENTS), f64::from(MAX_ARC_SEGMENTS)) as u32
    } else {
        MAX_ARC_SEGMENTS
    };
    Ok(sectors)
}

#[cfg(test)]
mod tests {
    use super::{
        ARC_SAGITTA_PX, MAX_ARC_SEGMENTS, arc_sagitta_px, cap_vertex_range, cap_vertex_stride,
        join_arc_segments, join_vertex_range, join_vertex_stride,
    };

    /// Mirror of `vs_disc_cap`'s node decode.
    fn decoded_cap_node(vertex_index: u32, arc_segments: u32) -> u32 {
        vertex_index / (3 * arc_segments)
    }

    /// Mirror of `vs_disc_join`'s node decode.
    fn decoded_join_node(vertex_index: u32, arc_segments: u32) -> u32 {
        let stride = 3 * join_arc_segments(arc_segments) + 3;
        vertex_index / stride
    }

    #[test]
    fn cap_and_join_strides_are_distinct() {
        for arc_segments in [8, 11, 14, 24, 32] {
            assert_eq!(cap_vertex_stride(arc_segments), u64::from(3 * arc_segments));
            assert_eq!(
                join_vertex_stride(arc_segments),
                u64::from(3 * join_arc_segments(arc_segments) + 3)
            );
        }
        assert_ne!(cap_vertex_stride(8), join_vertex_stride(8));
    }

    #[test]
    fn cap_range_decodes_only_the_target_node() {
        for arc_segments in [8, 11, 14, 24, 32] {
            let stride = 3 * arc_segments;
            for node in [0, 1, 2, 17, 1024] {
                let range = match cap_vertex_range(node, arc_segments) {
                    Ok(range) => range,
                    Err(error) => panic!("cap range failed: {error}"),
                };
                assert_eq!(range.end - range.start, stride);
                for index in [range.start, range.start + 1, range.end - 1] {
                    assert_eq!(
                        decoded_cap_node(index, arc_segments),
                        node,
                        "cap range {range:?} leaked node at index {index}"
                    );
                }
                // The first vertex after the range must belong to the next
                // node. The old 3N+3 stride failed this guard.
                assert_eq!(decoded_cap_node(range.end, arc_segments), node + 1);
            }
        }
    }

    #[test]
    fn join_range_decodes_exactly_the_internal_nodes() {
        for arc_segments in [8, 11, 14, 24, 32] {
            let range = match join_vertex_range(3, 7, arc_segments) {
                Ok(range) => range,
                Err(error) => panic!("join range failed: {error}"),
            };
            assert_eq!(
                range.end - range.start,
                4 * (3 * join_arc_segments(arc_segments) + 3)
            );
            assert_eq!(decoded_join_node(range.start, arc_segments), 3);
            assert_eq!(decoded_join_node(range.end - 1, arc_segments), 6);
        }
    }

    #[test]
    fn cap_range_rejects_u32_node_overflow() {
        assert!(cap_vertex_range(u32::MAX, 8).is_err());
    }

    #[test]
    fn shader_uses_the_same_stride_formulas() {
        let shader = include_str!("line.wgsl");
        assert!(shader.contains("let stride = 3u * u.arc_segments;"));
        assert!(shader.contains("let arc_vertices = 3u * ((u.arc_segments + 1u) / 2u);"));
        assert!(shader.contains("let stride = arc_vertices + 3u;"));
    }

    #[test]
    fn sagitta_boundary_is_documented() {
        let limit_half_width =
            ARC_SAGITTA_PX / (1.0 - (std::f64::consts::PI / f64::from(MAX_ARC_SEGMENTS)).cos());
        assert!(arc_sagitta_px(limit_half_width, MAX_ARC_SEGMENTS) <= ARC_SAGITTA_PX + 1e-9);
        assert!(arc_sagitta_px(limit_half_width + 0.1, MAX_ARC_SEGMENTS) > ARC_SAGITTA_PX);
    }
}
