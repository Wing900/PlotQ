//! Prepared frame state: ordered slots, typed targets, clips and draw stats.
use crate::draw::clip::ScissorAction;
use crate::draw::frame::{FrameError, FramePlan};
use crate::model::{LineId, PathId};

use super::curve::CurveUpdate;
use super::pipeline::LineTargetInfo;
use super::renderer::check_frame_id;
use super::resources::LineUpdate;
use super::{LineCap, LineError, LineJoin};

/// Work reported by one prepared line frame.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LineDrawStats {
    /// Number of lines that produced at least one draw.
    pub line_count: u32,
    /// Compact point count across drawn lines.
    pub point_count: u32,
    /// Vertices submitted by segment strips.
    pub segment_vertex_count: u64,
    /// Vertices submitted by join strips. Zero when Round joins replace the strip.
    pub join_vertex_count: u64,
    /// Vertices submitted by the Round cap/join disc pass.
    pub disc_vertex_count: u64,
    /// Draw calls submitted by the Round cap and join passes.
    pub disc_draw_calls: u32,
    /// Total non-indexed draw calls across segment, join and disc passes.
    pub draw_calls: u32,
    /// Point bytes uploaded during this prepare call.
    pub point_upload_bytes: u64,
    /// Run-id bytes uploaded during this prepare call.
    pub run_id_upload_bytes: u64,
    /// Uniform bytes written during this prepare call.
    pub uniform_upload_bytes: u64,
    /// Buffers/bind groups created during this prepare call.
    pub buffer_creations: u32,
    /// Source points scanned on this prepare call. View-only calls report 0.
    pub data_point_scans: u64,
    /// Number of dash lines drawn this frame.
    pub dash_line_count: u32,
    /// Conservative generated dash-vertex capacity for drawn dash lines.
    pub dash_vertex_bound: u64,
    /// Dash run-range/pattern/uniform/args bytes written this prepare call.
    pub dash_upload_bytes: u64,
    /// Points scanned by the GPU dash phase pass this prepare call.
    pub dash_scan_points: u64,
    /// GPU dash tessellation passes encoded this prepare call.
    pub dash_tessellations: u32,
    /// Number of curve paths that produced a draw.
    pub curve_count: u32,
    /// Curve command records resident across drawn paths.
    pub curve_command_count: u32,
    /// Planned generated point capacity across drawn paths.
    pub curve_point_capacity: u32,
    /// Curve runs across drawn paths.
    pub curve_run_count: u32,
    /// Curve command bytes uploaded this prepare call.
    pub curve_command_upload_bytes: u64,
    /// Curve bound bytes uploaded this prepare call.
    pub curve_bound_upload_bytes: u64,
    /// Curve round-cap point bytes uploaded this prepare call.
    pub curve_cap_upload_bytes: u64,
    /// Curve flatten expansions encoded this prepare call.
    pub curve_expansions: u32,
    /// Curve source commands scanned this prepare call.
    pub curve_scanned_commands: u64,
}

/// One prepared curve path in a frame plan.
#[derive(Debug)]
pub(crate) struct PlannedCurve {
    pub(crate) id: PathId,
    pub(crate) cap: LineCap,
    pub(crate) join: LineJoin,
    pub(crate) cap_count: u32,
}

#[derive(Debug)]
pub(crate) struct PlannedLine {
    pub(crate) id: LineId,
    pub(crate) runs: Vec<std::ops::Range<u32>>,
    pub(crate) cap: LineCap,
    pub(crate) join: LineJoin,
    pub(crate) arc_segments: u32,
    pub(crate) dash: bool,
}

/// Prepared item addressed by one frame slot.
#[derive(Debug, Clone, Copy)]
pub(crate) enum DrawTarget {
    /// Index into `LineFramePlan::items`.
    Line(usize),
    /// Index into `LineFramePlan::curves`.
    Curve(usize),
}

/// Prepared frame draw list. Resource uploads have already been queued before
/// the outer render pass begins. The plan belongs to the renderer that
/// prepared it and carries that prepare generation id and target size;
/// encoding it after a newer prepare, a target change, a resource removal or a
/// clear returns `LineError::StaleFramePlan` or
/// `LineError::PlanTargetMismatch`.
///
/// Draw encoding walks [`Self::ordered_slots`]. Each slot applies one clip
/// action and then emits its prepared item; an Artist's segment, join, cap,
/// dash and curve sub-passes stay contiguous inside its slot.
#[derive(Debug)]
pub struct LineFramePlan {
    frame: FramePlan,
    items: Vec<PlannedLine>,
    curves: Vec<PlannedCurve>,
    prepared: Vec<Option<DrawTarget>>,
    stats: LineDrawStats,
    frame_id: u64,
    target: LineTargetInfo,
}

impl LineFramePlan {
    pub(crate) fn new(frame_id: u64, target: LineTargetInfo, frame: FramePlan) -> Self {
        let prepared = vec![None; frame.len()];
        Self {
            frame,
            items: Vec::new(),
            curves: Vec::new(),
            prepared,
            stats: LineDrawStats::default(),
            frame_id,
            target,
        }
    }

    pub(crate) fn frame_id(&self) -> u64 {
        self.frame_id
    }

    /// Physical target size this plan was prepared for.
    pub fn target(&self) -> LineTargetInfo {
        self.target
    }

    /// Slot ids in draw order; the first entry draws first.
    pub fn ordered_slots(&self) -> &[u32] {
        self.frame.ordered_slots()
    }

    /// Stats for this frame's prepare step.
    pub fn stats(&self) -> LineDrawStats {
        self.stats
    }

    /// Whether this frame has any line draw.
    ///
    /// This keeps the single-kind meaning used before curves joined a frame:
    /// it reports lines only. For a unified frame use [`Self::draw_count`].
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Number of frame slots, one per requested line or path.
    pub fn slot_count(&self) -> usize {
        self.frame.len()
    }

    /// Number of slots that will encode at least one draw.
    ///
    /// Hidden, zero-width, zero-length and `Empty`-clipped slots are excluded;
    /// a frame returns zero here while the outer pass still clears once.
    pub fn draw_count(&self) -> usize {
        self.frame
            .ordered_slots()
            .iter()
            .enumerate()
            .filter(|(draw_index, slot)| {
                self.prepared(**slot).is_some()
                    && matches!(
                        self.clip_action(*draw_index, **slot),
                        Ok(ScissorAction::Set(_))
                    )
            })
            .count()
    }

    /// Number of lines with at least one finite run.
    pub fn line_count(&self) -> usize {
        self.items.len()
    }

    /// Number of curve paths with at least one finite run.
    pub fn curve_count(&self) -> usize {
        self.curves.len()
    }

    pub(crate) fn items(&self) -> &[PlannedLine] {
        &self.items
    }

    pub(crate) fn curve_items(&self) -> &[PlannedCurve] {
        &self.curves
    }

    pub(crate) fn prepared(&self, slot: u32) -> Option<DrawTarget> {
        self.prepared.get(slot as usize).copied().flatten()
    }

    /// Clip action for the slot the encoder is about to draw.
    ///
    /// The slot id is checked against the plan's ordered list, so a clip
    /// resolved for a different order fails instead of applying another
    /// Artist's scissor.
    pub(crate) fn clip_action(
        &self,
        draw_index: usize,
        slot: u32,
    ) -> Result<ScissorAction, LineError> {
        let clips = self.frame.clips();
        clips
            .action_for_slot(draw_index, slot, clips.target())
            .map_err(FrameError::Clip)
            .map_err(LineError::Frame)
    }

    pub(crate) fn line_slot(&self, index: usize) -> Result<u32, LineError> {
        self.frame
            .line_slot(index)
            .ok_or(LineError::InvalidConfiguration {
                name: "line slot mapping",
            })
    }

    pub(crate) fn path_slot(&self, index: usize) -> Result<u32, LineError> {
        self.frame
            .path_slot(index)
            .ok_or(LineError::InvalidConfiguration {
                name: "path slot mapping",
            })
    }

    /// Push one prepared curve for `slot`.
    ///
    /// `slot` comes from [`FramePlan::path_slot`] for the same request index.
    pub(crate) fn push_curve(&mut self, slot: u32, update: CurveUpdate) {
        if update.command_count == 0 || update.point_capacity == 0 {
            return;
        }
        self.stats.curve_count += 1;
        self.stats.curve_command_count += update.command_count;
        self.stats.curve_point_capacity += update.point_capacity;
        self.stats.curve_run_count += update.run_count;
        self.stats.curve_command_upload_bytes += update.command_upload_bytes;
        self.stats.curve_bound_upload_bytes += update.bound_upload_bytes;
        self.stats.curve_cap_upload_bytes += update.cap_upload_bytes;
        self.stats.curve_scanned_commands += update.scanned_commands;
        self.stats.uniform_upload_bytes += update.uniform_upload_bytes;
        self.stats.buffer_creations += update.buffer_creations;
        if update.expansion_encoded {
            self.stats.curve_expansions += 1;
        }
        self.stats.draw_calls +=
            2 + u32::from(update.appearance.cap == LineCap::Round && update.cap_count > 0);
        self.prepared[slot as usize] = Some(DrawTarget::Curve(self.curves.len()));
        self.curves.push(PlannedCurve {
            id: update.id,
            cap: update.appearance.cap,
            join: update.appearance.join,
            cap_count: update.cap_count,
        });
    }

    /// Push one prepared line for `slot`.
    ///
    /// `slot` comes from [`FramePlan::line_slot`] for the same request index.
    pub(crate) fn push(&mut self, slot: u32, id: LineId, update: LineUpdate) {
        if update.runs.is_empty() {
            return;
        }
        self.stats.line_count += 1;
        self.stats.point_count += update.plan.point_count;
        self.stats.segment_vertex_count += update.plan.segment_vertex_count;
        self.stats.join_vertex_count += update.plan.join_vertex_count;
        self.stats.disc_vertex_count += update.plan.disc_vertex_count;
        self.stats.disc_draw_calls += update.plan.disc_draw_calls;
        self.stats.draw_calls += update.plan.draw_calls;
        self.stats.point_upload_bytes += update.point_upload_bytes;
        self.stats.run_id_upload_bytes += update.run_id_upload_bytes;
        self.stats.uniform_upload_bytes += update.uniform_upload_bytes;
        self.stats.buffer_creations += update.buffer_creations;
        self.stats.data_point_scans += update.scanned_points as u64;
        let dash = update.dash;
        if let Some(dash) = dash {
            self.stats.dash_line_count += 1;
            self.stats.dash_vertex_bound += dash.vertex_bound;
            self.stats.dash_upload_bytes += dash.upload_bytes;
            self.stats.dash_scan_points += dash.scan_points;
            self.stats.dash_tessellations += dash.tessellations;
        }
        self.prepared[slot as usize] = Some(DrawTarget::Line(self.items.len()));
        self.items.push(PlannedLine {
            id,
            runs: update.runs,
            cap: update.appearance.cap,
            join: update.appearance.join,
            arc_segments: update.arc_segments,
            dash: dash.is_some(),
        });
    }
}

/// Check that a plan still belongs to the current generation and target.
pub(crate) fn check_plan_binding(
    prepared_frame: u64,
    current_frame: u64,
    prepared_target: LineTargetInfo,
    current_target: LineTargetInfo,
) -> Result<(), LineError> {
    check_frame_id(prepared_frame, current_frame)?;
    if prepared_target != current_target {
        return Err(LineError::PlanTargetMismatch {
            prepared: prepared_target,
            current: current_target,
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draw::clip::ClipTarget;
    use crate::draw::frame::{FrameSlot, FrameTarget, plan_frame};

    fn target(width: u32, height: u32) -> LineTargetInfo {
        LineTargetInfo {
            width,
            height,
            sample_count: 4,
        }
    }

    #[test]
    fn stale_generation_is_rejected() {
        let target = target(640, 480);
        assert!(matches!(
            check_plan_binding(3, 4, target, target),
            Err(LineError::StaleFramePlan {
                prepared: 3,
                current: 4
            })
        ));
    }

    #[test]
    fn target_change_is_rejected() {
        assert!(matches!(
            check_plan_binding(4, 4, target(640, 480), target(800, 600)),
            Err(LineError::PlanTargetMismatch { .. })
        ));
    }

    #[test]
    fn matching_binding_is_accepted() {
        let target = target(640, 480);
        assert!(check_plan_binding(4, 4, target, target).is_ok());
    }

    #[test]
    fn slot_and_draw_counts_cover_both_kinds() {
        let clip_target = match ClipTarget::new(640, 480) {
            Ok(clip_target) => clip_target,
            Err(error) => panic!("clip target rejected: {error}"),
        };
        let slots = [
            FrameSlot {
                slot: 0,
                target: FrameTarget::Line(0),
                zorder: 1.0,
                insertion_index: 0,
                clip: None,
            },
            FrameSlot {
                slot: 1,
                target: FrameTarget::Path(0),
                zorder: 2.0,
                insertion_index: 1,
                clip: None,
            },
        ];
        let frame = match plan_frame(clip_target, 1, 1, &slots) {
            Ok(frame) => frame,
            Err(error) => panic!("frame rejected: {error}"),
        };
        let plan = LineFramePlan::new(1, target(640, 480), frame);
        assert_eq!(plan.slot_count(), 2);
        assert_eq!(plan.draw_count(), 0);
        assert!(plan.is_empty());
    }
}
