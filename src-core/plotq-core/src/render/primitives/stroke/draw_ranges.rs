//! Exact CPU draw ranges for the existing solid/Round passes.
use super::round_geometry::{cap_vertex_range, join_vertex_range};
use super::{LineCap, LineError, LineJoin};
use std::ops::Range;

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct RoundPassRanges {
    pub(super) caps: Vec<Range<u32>>,
    pub(super) joins: Vec<Range<u32>>,
}

/// Build the exact virtual vertex ranges submitted by the Round passes.
///
/// Cap and join use different strides. This function is shared by `encode`
/// and the regression tests so the submitted range and the resource statistics
/// cannot drift apart again.
pub(super) fn round_pass_ranges(
    runs: &[Range<u32>],
    cap: LineCap,
    join: LineJoin,
    arc_segments: u32,
) -> Result<RoundPassRanges, LineError> {
    let mut ranges = RoundPassRanges::default();
    if cap == LineCap::Round {
        for run in runs {
            if run.end - run.start < 2 {
                continue;
            }
            ranges.caps.push(cap_vertex_range(run.start, arc_segments)?);
            ranges
                .caps
                .push(cap_vertex_range(run.end - 1, arc_segments)?);
        }
    }
    if join == LineJoin::Round {
        for run in runs {
            if run.end - run.start < 3 {
                continue;
            }
            ranges
                .joins
                .push(join_vertex_range(run.start + 1, run.end - 1, arc_segments)?);
        }
    }
    Ok(ranges)
}

pub(super) fn vertex_range(start: u32, end: u32) -> Result<Range<u32>, LineError> {
    scaled_vertex_range(start, end, 6, "vertices")
}

fn scaled_vertex_range(
    start: u32,
    end: u32,
    stride: u32,
    resource: &'static str,
) -> Result<Range<u32>, LineError> {
    if end <= start || stride == 0 {
        return Err(LineError::InvalidConfiguration { name: "run range" });
    }
    let start = start.checked_mul(stride).ok_or(LineError::LimitExceeded {
        resource,
        required: u64::from(start) * u64::from(stride),
        limit: u64::from(u32::MAX),
    })?;
    let end = end.checked_mul(stride).ok_or(LineError::LimitExceeded {
        resource,
        required: u64::from(end) * u64::from(stride),
        limit: u64::from(u32::MAX),
    })?;
    Ok(start..end)
}
