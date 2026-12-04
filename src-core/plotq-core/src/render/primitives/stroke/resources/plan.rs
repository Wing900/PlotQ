//! Capacity and draw-cost planning for prepared solid lines.
use super::{
    LineAppearance, LineCap, LineError, LineJoin, MAX_ARC_SEGMENTS, MIN_ARC_SEGMENTS,
    POINT_STRIDE_BYTES, PreparedLine, RUN_ID_STRIDE_BYTES, VERTICES_PER_NODE, cap_vertex_stride,
    join_vertex_stride,
};

/// Capacity and draw-size plan for one prepared line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineResourcePlan {
    /// Point count in the compact finite-run encoding.
    pub point_count: u32,
    /// Resident point bytes at [`POINT_STRIDE_BYTES`].
    pub point_bytes: u64,
    /// Resident run-id bytes at [`RUN_ID_STRIDE_BYTES`].
    pub run_id_bytes: u64,
    /// Vertices submitted by the segment strip.
    pub segment_vertex_count: u64,
    /// Vertices submitted by the join strip. Zero for Round joins.
    pub join_vertex_count: u64,
    /// Vertices submitted by the Round cap/join pass, including the exterior
    /// arc fan and the interior join triangle.
    pub disc_vertex_count: u64,
    /// Draw calls submitted by the Round cap/join disc pass.
    pub disc_draw_calls: u32,
    /// Total vertices submitted by all passes.
    pub total_vertex_count: u64,
    /// Total non-indexed draw calls across all passes.
    pub draw_calls: u32,
    /// Number of finite runs.
    pub run_count: u32,
    /// Conservative generated-vertex capacity for a dash line. Zero for solid.
    pub dash_vertex_bound: u64,
}

impl LineResourcePlan {
    /// Compute the Butt/Miter baseline plan for one prepared line.
    ///
    /// This compatibility entry keeps existing callers and tests on the
    /// original 12N/two-draw baseline. Use [`Self::from_prepared_with`] when the
    /// selected cap/join can enable the Round disc pass.
    pub fn from_prepared(prepared: &PreparedLine) -> Result<Self, LineError> {
        Self::from_prepared_with(prepared, LineAppearance::default(), 0)
    }

    /// Compute checked CPU/GPU capacities for one prepared line and appearance.
    ///
    /// `arc_segments` is the fan sector count used by the Round disc pass. It is
    /// ignored for Butt/Miter/Bevel plans and must be in
    /// `MIN_ARC_SEGMENTS..=MAX_ARC_SEGMENTS` when any Round cap/join is used.
    pub fn from_prepared_with(
        prepared: &PreparedLine,
        appearance: LineAppearance,
        arc_segments: u32,
    ) -> Result<Self, LineError> {
        let round_cap = appearance.cap == LineCap::Round;
        let round_join = appearance.join == LineJoin::Round;
        if (round_cap || round_join)
            && !(MIN_ARC_SEGMENTS..=MAX_ARC_SEGMENTS).contains(&arc_segments)
        {
            return Err(LineError::InvalidConfiguration {
                name: "arc_segments",
            });
        }
        let point_count =
            u32::try_from(prepared.point_count()).map_err(|_| LineError::LimitExceeded {
                resource: "points",
                required: prepared.point_count() as u64,
                limit: u64::from(u32::MAX),
            })?;
        let point_bytes = u64::from(point_count)
            .checked_mul(POINT_STRIDE_BYTES)
            .ok_or(LineError::LimitExceeded {
                resource: "point bytes",
                required: u64::MAX,
                limit: u64::MAX,
            })?;
        let run_id_bytes = u64::from(point_count)
            .checked_mul(RUN_ID_STRIDE_BYTES)
            .ok_or(LineError::LimitExceeded {
                resource: "run id bytes",
                required: u64::MAX,
                limit: u64::MAX,
            })?;
        let segment_vertex_count = u64::from(point_count)
            .checked_mul(VERTICES_PER_NODE)
            .ok_or(LineError::LimitExceeded {
                resource: "segment vertices",
                required: u64::MAX,
                limit: u64::MAX,
            })?;
        let join_vertex_count = if round_join { 0 } else { segment_vertex_count };
        let run_count =
            u32::try_from(prepared.runs().len()).map_err(|_| LineError::LimitExceeded {
                resource: "runs",
                required: prepared.runs().len() as u64,
                limit: u64::from(u32::MAX),
            })?;

        let cap_stride = cap_vertex_stride(arc_segments);
        let join_stride = join_vertex_stride(arc_segments);
        let mut cap_nodes = 0_u64;
        let mut join_nodes = 0_u64;
        let mut disc_draw_calls = 0_u32;
        for run in prepared.runs() {
            let length = run.end - run.start;
            if length < 2 {
                continue;
            }
            if round_cap {
                cap_nodes += 2;
                disc_draw_calls =
                    disc_draw_calls
                        .checked_add(2)
                        .ok_or(LineError::LimitExceeded {
                            resource: "disc draw calls",
                            required: u64::MAX,
                            limit: u64::from(u32::MAX),
                        })?;
            }
            if round_join && length >= 3 {
                join_nodes += u64::from(length - 2);
                disc_draw_calls =
                    disc_draw_calls
                        .checked_add(1)
                        .ok_or(LineError::LimitExceeded {
                            resource: "disc draw calls",
                            required: u64::MAX,
                            limit: u64::from(u32::MAX),
                        })?;
            }
        }
        let cap_vertex_count =
            cap_nodes
                .checked_mul(cap_stride)
                .ok_or(LineError::LimitExceeded {
                    resource: "disc vertices",
                    required: u64::MAX,
                    limit: u64::MAX,
                })?;
        let join_disc_vertex_count =
            join_nodes
                .checked_mul(join_stride)
                .ok_or(LineError::LimitExceeded {
                    resource: "disc vertices",
                    required: u64::MAX,
                    limit: u64::MAX,
                })?;
        let disc_vertex_count = cap_vertex_count.checked_add(join_disc_vertex_count).ok_or(
            LineError::LimitExceeded {
                resource: "disc vertices",
                required: u64::MAX,
                limit: u64::MAX,
            },
        )?;
        let total_vertex_count = segment_vertex_count
            .checked_add(join_vertex_count)
            .and_then(|value| value.checked_add(disc_vertex_count))
            .ok_or(LineError::LimitExceeded {
                resource: "total vertices",
                required: u64::MAX,
                limit: u64::MAX,
            })?;
        let mut draw_calls = u64::from(run_count);
        if !round_join {
            draw_calls =
                draw_calls
                    .checked_add(u64::from(run_count))
                    .ok_or(LineError::LimitExceeded {
                        resource: "draw calls",
                        required: u64::MAX,
                        limit: u64::from(u32::MAX),
                    })?;
        }
        draw_calls =
            draw_calls
                .checked_add(u64::from(disc_draw_calls))
                .ok_or(LineError::LimitExceeded {
                    resource: "draw calls",
                    required: u64::MAX,
                    limit: u64::from(u32::MAX),
                })?;
        let draw_calls = u32::try_from(draw_calls).map_err(|_| LineError::LimitExceeded {
            resource: "draw calls",
            required: draw_calls,
            limit: u64::from(u32::MAX),
        })?;
        Ok(Self {
            point_count,
            point_bytes,
            run_id_bytes,
            segment_vertex_count,
            join_vertex_count,
            disc_vertex_count,
            disc_draw_calls,
            total_vertex_count,
            draw_calls,
            run_count,
            dash_vertex_bound: 0,
        })
    }
}
