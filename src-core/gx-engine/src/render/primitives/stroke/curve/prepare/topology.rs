//! Source command topology, subpaths and ClosePath adjacency encoding.
use super::{
    CurveCommand, CurveLimits, CurveTolerance, LineError, LineView, Path2D, PathCommand,
    PreparedCurve, Revision, encode_point,
};

impl PreparedCurve {
    pub(super) fn build(
        path: &Path2D,
        view: &LineView,
        limits: CurveLimits,
        tolerance: CurveTolerance,
    ) -> Result<Self, LineError> {
        let commands = path.data().commands();
        if commands.len() > limits.max_commands {
            return Err(LineError::LimitExceeded {
                resource: "curve commands",
                required: commands.len() as u64,
                limit: limits.max_commands as u64,
            });
        }
        let scale = view.scale();
        let Some(anchor) = find_anchor(commands) else {
            return Ok(Self::empty(
                path.revisions().data,
                anchor_or_zero(commands),
                view,
                limits,
                tolerance,
                commands.len(),
            ));
        };
        let subpath_count = commands.iter().filter(|command| command.is_move()).count();
        let record_capacity = commands
            .len()
            .checked_add(subpath_count.saturating_mul(2))
            .ok_or(LineError::LimitExceeded {
                resource: "curve commands",
                required: u64::MAX,
                limit: limits.max_commands as u64,
            })?;
        let mut records = Vec::new();
        records
            .try_reserve(record_capacity)
            .map_err(|_| LineError::AllocationFailed)?;
        let mut cap_points = Vec::new();
        cap_points
            .try_reserve(commands.len().saturating_mul(2))
            .map_err(|_| LineError::AllocationFailed)?;
        let mut pending = Vec::new();
        pending
            .try_reserve(commands.len())
            .map_err(|_| LineError::AllocationFailed)?;
        let mut max_abs_local = [0.0_f64; 2];
        let mut run_count = 0_u32;
        let mut closed_run_count = 0_u32;
        let mut subpath_start: Option<[f64; 2]> = None;
        let mut current: Option<[f64; 2]> = None;
        let mut subpath_closed = false;
        let mut generated_bound = 1_u32;

        for command in commands {
            match *command {
                PathCommand::MoveTo(point) => {
                    commit_subpath(
                        &mut pending,
                        &mut records,
                        &mut cap_points,
                        &mut run_count,
                        &mut closed_run_count,
                        subpath_start,
                        false,
                        generated_bound,
                        anchor,
                        scale,
                        limits.max_error_px,
                        &mut max_abs_local,
                    )?;
                    generated_bound = 1;
                    subpath_closed = false;
                    subpath_start = Some(point);
                    current = Some(point);
                }
                PathCommand::LineTo(to) => {
                    let start = current.ok_or(LineError::InvalidConfiguration {
                        name: "curve current point",
                    })?;
                    current = Some(to);
                    if start == to {
                        continue;
                    }
                    subpath_closed = false;
                    generated_bound += 1;
                    pending.push(CurveCommand {
                        p0: encode_point(
                            start,
                            anchor,
                            scale,
                            limits.max_error_px,
                            &mut max_abs_local,
                        )?,
                        p1: encode_point(
                            start,
                            anchor,
                            scale,
                            limits.max_error_px,
                            &mut max_abs_local,
                        )?,
                        p2: encode_point(
                            to,
                            anchor,
                            scale,
                            limits.max_error_px,
                            &mut max_abs_local,
                        )?,
                        p3: encode_point(
                            to,
                            anchor,
                            scale,
                            limits.max_error_px,
                            &mut max_abs_local,
                        )?,
                        run_id: 0,
                        flags: CurveCommand::LINE,
                    });
                }
                PathCommand::QuadTo { control, to } => {
                    let start = current.ok_or(LineError::InvalidConfiguration {
                        name: "curve current point",
                    })?;
                    current = Some(to);
                    if start == control && control == to {
                        continue;
                    }
                    subpath_closed = false;
                    let c1 = add(start, mul(sub(control, start), 2.0 / 3.0));
                    let c2 = add(to, mul(sub(control, to), 2.0 / 3.0));
                    // Agg `curve4_div` takes the silent-chord branch only when
                    // both control points project strictly inside the chord, so
                    // a chord-exact curve adds no interior vertex.
                    generated_bound += if chord_exact(start, c1, c2, to) { 1 } else { 2 };
                    pending.push(CurveCommand {
                        p0: encode_point(
                            start,
                            anchor,
                            scale,
                            limits.max_error_px,
                            &mut max_abs_local,
                        )?,
                        p1: encode_point(
                            c1,
                            anchor,
                            scale,
                            limits.max_error_px,
                            &mut max_abs_local,
                        )?,
                        p2: encode_point(
                            c2,
                            anchor,
                            scale,
                            limits.max_error_px,
                            &mut max_abs_local,
                        )?,
                        p3: encode_point(
                            to,
                            anchor,
                            scale,
                            limits.max_error_px,
                            &mut max_abs_local,
                        )?,
                        run_id: 0,
                        flags: 0,
                    });
                }
                PathCommand::CubicTo {
                    control1,
                    control2,
                    to,
                } => {
                    let start = current.ok_or(LineError::InvalidConfiguration {
                        name: "curve current point",
                    })?;
                    current = Some(to);
                    if start == control1 && control1 == control2 && control2 == to {
                        continue;
                    }
                    subpath_closed = false;
                    generated_bound += if chord_exact(start, control1, control2, to) {
                        1
                    } else {
                        2
                    };
                    pending.push(CurveCommand {
                        p0: encode_point(
                            start,
                            anchor,
                            scale,
                            limits.max_error_px,
                            &mut max_abs_local,
                        )?,
                        p1: encode_point(
                            control1,
                            anchor,
                            scale,
                            limits.max_error_px,
                            &mut max_abs_local,
                        )?,
                        p2: encode_point(
                            control2,
                            anchor,
                            scale,
                            limits.max_error_px,
                            &mut max_abs_local,
                        )?,
                        p3: encode_point(
                            to,
                            anchor,
                            scale,
                            limits.max_error_px,
                            &mut max_abs_local,
                        )?,
                        run_id: 0,
                        flags: 0,
                    });
                }
                PathCommand::ClosePath => {
                    // Consecutive close commands describe an empty subpath.
                    if subpath_closed {
                        continue;
                    }
                    commit_subpath(
                        &mut pending,
                        &mut records,
                        &mut cap_points,
                        &mut run_count,
                        &mut closed_run_count,
                        subpath_start,
                        true,
                        generated_bound,
                        anchor,
                        scale,
                        limits.max_error_px,
                        &mut max_abs_local,
                    )?;
                    generated_bound = 1;
                    subpath_closed = true;
                    current = subpath_start;
                }
            }
        }
        commit_subpath(
            &mut pending,
            &mut records,
            &mut cap_points,
            &mut run_count,
            &mut closed_run_count,
            subpath_start,
            false,
            generated_bound,
            anchor,
            scale,
            limits.max_error_px,
            &mut max_abs_local,
        )?;
        if records.len() > limits.max_commands {
            return Err(LineError::LimitExceeded {
                resource: "curve commands",
                required: records.len() as u64,
                limit: limits.max_commands as u64,
            });
        }
        let mut prepared = Self {
            data_revision: path.revisions().data,
            anchor,
            commands: records,
            bounds: Vec::new(),
            cap_points,
            run_count,
            closed_run_count,
            point_capacity: 0,
            max_abs_local,
            capacity_scale: [0.0, 0.0],
            tolerance_px: tolerance.max_error_px(),
            max_depth: limits.max_subdivision_depth,
            max_segments_per_curve: limits.max_segments_per_curve,
            scanned_commands: commands.len(),
        };
        prepared.compute_bounds(view, limits, tolerance)?;
        Ok(prepared)
    }

    fn empty(
        data_revision: Revision,
        anchor: [f64; 2],
        view: &LineView,
        limits: CurveLimits,
        tolerance: CurveTolerance,
        scanned_commands: usize,
    ) -> Self {
        Self {
            data_revision,
            anchor,
            commands: Vec::new(),
            bounds: Vec::new(),
            cap_points: Vec::new(),
            run_count: 0,
            closed_run_count: 0,
            point_capacity: 0,
            max_abs_local: [0.0, 0.0],
            capacity_scale: view.scale(),
            tolerance_px: tolerance.max_error_px(),
            max_depth: limits.max_subdivision_depth,
            max_segments_per_curve: limits.max_segments_per_curve,
            scanned_commands,
        }
    }
}
/// Commit one staged subpath as either an open run with caps or a closed run
/// without caps.
///
/// The closed form repeats the last distinct vertex and the subpath start at
/// the ends of the run so every join, including the seam, is an ordinary
/// interior join between neighbouring generated nodes. When the subpath ends
/// exactly at its start there is no closing chord to repeat, so the run ends on
/// a duplicate of its own first node and the stroke shader supplies the seam
/// neighbour by wrapping that last node's successor. Matching Agg
/// 2.4 `vertex_sequence::close(true)` the trailing vertex is dropped first when
/// it coincides with the subpath start, and a subpath that still has fewer than
/// three vertices is stroked as an open run (`vcgen_stroke::rewind` sets
/// `m_closed = 0` when `size < 3`).
///
/// Open caps are taken from the surviving topology, so dropping the trailing
/// vertex that returns to the start also moves the end cap onto the vertex that
/// the segment strip actually ends at.
///
/// Coincidence is exact f32 equality of the anchor-local encoding, so the CPU
/// decision and the flatten pass `accept_point` duplicate drop agree by
/// construction. This is a data-space rule; Agg compares device-space distance
/// against `1e-14`, which only differs for a seam shorter than one f32 ulp.
#[allow(clippy::too_many_arguments)]
fn commit_subpath(
    pending: &mut Vec<CurveCommand>,
    records: &mut Vec<CurveCommand>,
    cap_points: &mut Vec<[f32; 2]>,
    run_count: &mut u32,
    closed_run_count: &mut u32,
    start: Option<[f64; 2]>,
    close: bool,
    generated_bound: u32,
    anchor: [f64; 2],
    scale: [f64; 2],
    budget_px: f64,
    max_abs_local: &mut [f64; 2],
) -> Result<(), LineError> {
    if pending.is_empty() {
        pending.clear();
        return Ok(());
    }
    let start = start.ok_or(LineError::InvalidConfiguration {
        name: "curve subpath start",
    })?;
    let start_local = encode_point(start, anchor, scale, budget_px, max_abs_local)?;
    let mut generated_bound = generated_bound;
    if close {
        while pending
            .last()
            .is_some_and(|record| record.is_line() && record.p3 == start_local)
        {
            pending.pop();
            generated_bound = generated_bound.saturating_sub(1);
        }
        if pending.is_empty() {
            return Ok(());
        }
    }
    let closed = close && generated_bound >= 3;
    let first_local = pending[0].p0;
    let last_local = pending[pending.len() - 1].p3;
    let seam_repeats = closed && last_local != start_local;
    let run_id = *run_count;
    if run_id >= 0x7fff_ffff {
        return Err(LineError::LimitExceeded {
            resource: "curve runs",
            required: u64::from(run_id) + 1,
            limit: 0x7fff_ffff,
        });
    }
    if seam_repeats {
        let mut leading = line_record(last_local, start_local, true);
        leading.run_id = run_id;
        leading.flags |= CurveCommand::CLOSED_RUN;
        records.push(leading);
    }
    for (index, mut record) in pending.drain(..).enumerate() {
        record.run_id = run_id;
        if closed {
            record.flags |= CurveCommand::CLOSED_RUN;
        }
        if index == 0 && !seam_repeats {
            record.flags |= CurveCommand::FIRST;
        }
        records.push(record);
    }
    if seam_repeats {
        let mut trailing = line_record(last_local, start_local, false);
        trailing.run_id = run_id;
        trailing.flags |= CurveCommand::CLOSED_RUN;
        records.push(trailing);
    }
    if !closed {
        push_cap(cap_points, first_local)?;
        push_cap(cap_points, last_local)?;
    }
    *run_count = run_id + 1;
    if closed {
        *closed_run_count += 1;
    }
    Ok(())
}

fn line_record(p0: [f32; 2], p3: [f32; 2], first: bool) -> CurveCommand {
    let mut flags = CurveCommand::LINE;
    if first {
        flags |= CurveCommand::FIRST;
    }
    CurveCommand {
        p0,
        p1: p0,
        p2: p3,
        p3,
        run_id: 0,
        flags,
    }
}
fn find_anchor(commands: &[PathCommand]) -> Option<[f64; 2]> {
    let mut current: Option<[f64; 2]> = None;
    let mut subpath_start: Option<[f64; 2]> = None;
    for command in commands {
        match *command {
            PathCommand::MoveTo(point) => {
                current = Some(point);
                subpath_start = Some(point);
            }
            PathCommand::LineTo(to) => {
                let start = current?;
                if start != to {
                    return Some(start);
                }
                current = Some(to);
            }
            PathCommand::QuadTo { control, to } => {
                let start = current?;
                if !(start == control && control == to) {
                    return Some(start);
                }
                current = Some(to);
            }
            PathCommand::CubicTo {
                control1,
                control2,
                to,
            } => {
                let start = current?;
                if !(start == control1 && control1 == control2 && control2 == to) {
                    return Some(start);
                }
                current = Some(to);
            }
            // Agg restarts the next subpath at the previous `MOVETO` point, so
            // the closing seam is anchored at the subpath start.
            PathCommand::ClosePath => current = subpath_start,
        }
    }
    None
}

fn anchor_or_zero(commands: &[PathCommand]) -> [f64; 2] {
    commands
        .iter()
        .find_map(|command| match command {
            PathCommand::MoveTo(point) => Some(*point),
            _ => None,
        })
        .unwrap_or([0.0, 0.0])
}

/// Record one end cap at an already encoded anchor-local vertex.
fn push_cap(cap_points: &mut Vec<[f32; 2]>, local: [f32; 2]) -> Result<(), LineError> {
    cap_points
        .try_reserve(1)
        .map_err(|_| LineError::AllocationFailed)?;
    cap_points.push(local);
    Ok(())
}

fn sub(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0] - b[0], a[1] - b[1]]
}

fn add(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0] + b[0], a[1] + b[1]]
}

fn mul(a: [f64; 2], scale: f64) -> [f64; 2] {
    [a[0] * scale, a[1] * scale]
}

/// Whether Agg's `curve4_div` would emit only the chord for this cubic.
///
/// The silent-chord branch requires both control points to be collinear with
/// the chord and to project strictly inside it. The test is done in data space:
/// collinearity and the projection parameter are invariant under the invertible
/// linear axis transform, so the answer does not depend on the view and stays
/// valid while the cached encoding is reused across pans and zooms.
fn chord_exact(p0: [f64; 2], p1: [f64; 2], p2: [f64; 2], p3: [f64; 2]) -> bool {
    let d = sub(p3, p0);
    let chord2 = d[0] * d[0] + d[1] * d[1];
    if chord2 == 0.0 {
        return false;
    }
    let v1 = sub(p1, p0);
    let v2 = sub(p2, p0);
    if v1[0] * d[1] - v1[1] * d[0] != 0.0 || v2[0] * d[1] - v2[1] * d[0] != 0.0 {
        return false;
    }
    let t1 = (v1[0] * d[0] + v1[1] * d[1]) / chord2;
    let t2 = (v2[0] * d[0] + v2[1] * d[1]) / chord2;
    t1 > 0.0 && t1 < 1.0 && t2 > 0.0 && t2 < 1.0
}
