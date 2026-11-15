//! Compute encoding, submission hand-off and frame-local dispatch observations.
//!
//! # Submission protocol
//!
//! [`LineRenderer::encode_compute_tracked`] records the dash and curve compute
//! it encodes so the render pass in the same command buffer can use the
//! results. The command buffer is still unsubmitted at that point. The caller
//! must end the frame with exactly one of:
//!
//! - [`LineRenderer::commit_submission`] after `Queue::submit`, which keeps the
//!   caches resident and advances arena retirement on queue completion;
//! - [`LineRenderer::abort_compute`] when the encoder is dropped without a
//!   submit, which restores exactly the compute that frame had encoded.
//!
//! Both confirmation calls check the plan's renderer instance first: a plan
//! prepared by another renderer returns [`LineError::PlanInstanceMismatch`]
//! and changes no pending, computed or resident state. That check deliberately
//! ignores the frame id, so a caller may still confirm or abort an older
//! generation it owns; generation matching stays a per-record decision inside
//! [`ComputeSubmission`].
//!
//! A tracked encode also drops a record left behind by a different frame
//! before encoding, so a caller that forgets both calls cannot make the next
//! frame reuse compute that never executed. The un-tracked
//! [`LineRenderer::encode_compute`] convenience keeps the historical
//! immediate-commit contract for the opaque route.
use super::super::curve::CurvePending;
use super::super::dash::DashPending;
use super::super::frame::{LineRendererInstance, check_plan_owner};
use super::super::{LineComputeStats, LineError, LineFramePlan};
use super::{LineRenderer, PendingCompute};
use crate::model::{LineId, PathId};
use crate::render::upload::FrameToken;

/// Submission state for the compute this renderer has encoded.
///
/// Device-free so the owner and generation rules can be tested without a GPU.
/// The renderer applies the invalidation returned by [`Self::abort`] to its
/// resident resources.
#[derive(Debug, Default)]
pub(super) struct ComputeSubmission {
    pending: Option<PendingCompute>,
    computed_frame: Option<u64>,
}

impl ComputeSubmission {
    pub(super) const fn computed_frame(&self) -> Option<u64> {
        self.computed_frame
    }

    pub(super) fn mark_computed(&mut self, frame_id: u64) {
        self.computed_frame = Some(frame_id);
    }

    pub(super) fn clear_computed(&mut self) {
        self.computed_frame = None;
    }

    pub(super) fn reset(&mut self) {
        self.pending = None;
        self.computed_frame = None;
    }

    /// Take a record left by a different frame before encoding `current`.
    pub(super) fn take_stale(&mut self, current: u64) -> Option<PendingCompute> {
        self.pending.take_if(|pending| pending.frame_id != current)
    }

    fn same_frame_pending(&self, frame_id: u64) -> bool {
        self.pending
            .as_ref()
            .is_some_and(|pending| pending.frame_id == frame_id)
    }

    pub(super) fn record(&mut self, record: PendingCompute) {
        match self.pending.as_mut() {
            Some(pending) if pending.frame_id == record.frame_id => {
                pending.dash.extend(record.dash);
                pending.curves.extend(record.curves);
            }
            _ => self.pending = Some(record),
        }
    }

    fn take_same_frame(&mut self, frame_id: u64) -> Option<PendingCompute> {
        self.pending.take_if(|pending| pending.frame_id == frame_id)
    }

    /// Confirm an owned plan's compute after `Queue::submit`.
    ///
    /// A foreign plan returns [`LineError::PlanInstanceMismatch`] before any
    /// state changes. An owned older plan is accepted; it only clears a record
    /// whose frame id matches exactly.
    pub(super) fn commit(
        &mut self,
        owner: LineRendererInstance,
        current: LineRendererInstance,
        frame_id: u64,
    ) -> Result<(), LineError> {
        check_plan_owner(owner, current)?;
        self.commit_validated(frame_id);
        Ok(())
    }

    /// Confirmation path after the owner check already passed.
    pub(super) fn commit_validated(&mut self, frame_id: u64) {
        if self.same_frame_pending(frame_id) {
            self.pending = None;
        }
    }

    /// Invalidate an owned plan's record and return the compute to restore.
    ///
    /// A foreign plan returns [`LineError::PlanInstanceMismatch`] before any
    /// state changes.
    pub(super) fn abort(
        &mut self,
        owner: LineRendererInstance,
        current: LineRendererInstance,
        frame_id: u64,
    ) -> Result<Option<PendingCompute>, LineError> {
        check_plan_owner(owner, current)?;
        Ok(self.abort_validated(frame_id))
    }

    /// Abort path after `validate_plan` already checked the owner.
    pub(super) fn abort_validated(&mut self, frame_id: u64) -> Option<PendingCompute> {
        let pending = self.take_same_frame(frame_id);
        if self.computed_frame == Some(frame_id) {
            self.computed_frame = None;
        }
        pending
    }
}

impl LineRenderer {
    /// Encode dash phase scans and tessellation before the render pass.
    ///
    /// Solid-only plans encode nothing. Dash plans must call this once after
    /// [`Self::prepare_frame`] and before [`Self::encode`]; the render entry
    /// point rejects a plan whose dash compute has not been encoded. The
    /// compute passes are part of the caller's command encoder and submission.
    ///
    /// This convenience declares the encoded caches resident immediately, as
    /// the opaque route expects. A caller that may drop the encoder without
    /// submitting must use [`Self::encode_compute_tracked`] and
    /// [`Self::abort_compute`] instead.
    pub fn encode_compute(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        plan: &LineFramePlan,
    ) -> Result<(), LineError> {
        self.encode_compute_tracked(encoder, plan)?;
        // The tracked encode validated the plan, so the owner check cannot
        // reject it here.
        self.commit_compute(plan)
    }

    /// Encode compute work and report what was observed.
    ///
    /// `curve_compute_calls` counts prepared curves handed to their compute
    /// encoder, including fully cached curves that issue no pass.
    /// `curve_expansion_compute_calls` counts curves whose flatten expansion was
    /// pending at prepare time. `dash_compute_calls` counts dash resources whose
    /// encoder reported at least one encoded pass. The curve/dash modules own
    /// the exact pass and dispatch counts and do not expose them here.
    ///
    /// The encode is transactional for the caches it touches: a failure
    /// restores every request it had marked encoded before returning the error.
    /// On success the caller owns the command buffer and must call
    /// [`Self::commit_compute`] after submission or [`Self::abort_compute`] if
    /// it drops the encoder. See the module documentation.
    pub fn encode_compute_tracked(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        plan: &LineFramePlan,
    ) -> Result<LineComputeStats, LineError> {
        self.validate_plan(plan)?;
        self.uploads
            .borrow_mut()
            .flush(FrameToken::new(plan.frame_id()), encoder);
        if self.submission.computed_frame() == Some(plan.frame_id()) {
            return Ok(LineComputeStats::default());
        }
        self.abort_stale_compute(plan.frame_id());

        let mut stats = LineComputeStats::default();
        let mut dash_marks = Vec::new();
        let mut curve_marks = Vec::new();
        let encoded = self.encode_compute_passes(
            encoder,
            plan,
            &mut stats,
            &mut dash_marks,
            &mut curve_marks,
        );
        if let Err(error) = encoded {
            if let Some(pending) = self.submission.abort_validated(plan.frame_id()) {
                self.invalidate_marks(&pending.dash, &pending.curves);
            }
            self.invalidate_marks(&dash_marks, &curve_marks);
            return Err(error);
        }
        if !dash_marks.is_empty() || !curve_marks.is_empty() {
            self.submission.record(PendingCompute {
                frame_id: plan.frame_id(),
                dash: dash_marks,
                curves: curve_marks,
            });
        }
        self.submission.mark_computed(plan.frame_id());
        Ok(stats)
    }

    /// Confirm that the encoder carrying this plan's compute was submitted.
    ///
    /// The plan must belong to this renderer. A foreign plan returns
    /// [`LineError::PlanInstanceMismatch`] without touching the pending record,
    /// the computed generation or resident resources, so two renderers whose
    /// frame counters happen to agree cannot confirm each other's work. An
    /// owned plan from an older generation is accepted; it clears only a
    /// pending record or upload transaction belonging to that generation,
    /// because a late confirmation must not discard a newer frame's work.
    /// Calling it for a plan that is no longer pending is a no-op.
    pub fn commit_compute(&mut self, plan: &LineFramePlan) -> Result<(), LineError> {
        self.submission
            .commit(plan.renderer_instance(), self.instance, plan.frame_id())?;
        self.confirm_frame_resources(plan.frame_id());
        Ok(())
    }

    /// Confirm an externally submitted frame, including arena retirement.
    ///
    /// Call after submitting the encoder containing this plan on `queue`.
    /// Unlike compute-only confirmation, this also records the queue completion
    /// boundary needed to recycle shared arena leases. Older owned plans remain
    /// valid confirmations; the queue must belong to this renderer's device.
    ///
    /// # Errors
    ///
    /// A foreign plan is rejected without committing state or registering a callback.
    pub fn commit_submission(
        &mut self,
        queue: &wgpu::Queue,
        plan: &LineFramePlan,
    ) -> Result<(), LineError> {
        self.commit_compute(plan)?;
        self.after_submit_validated(queue, plan);
        Ok(())
    }

    /// Confirm an internally validated submission and its resource lifetime.
    pub(crate) fn commit_submission_validated(
        &mut self,
        queue: &wgpu::Queue,
        plan: &LineFramePlan,
    ) {
        self.commit_compute_validated(plan);
        self.after_submit_validated(queue, plan);
    }

    /// Confirm a plan this renderer already validated.
    ///
    /// Internal frame entries call this after their own [`Self::validate_plan`]
    /// or tracked encode accepted the same plan, so repeating the owner check
    /// would re-decide what they already decided. Callers outside the engine
    /// use [`Self::commit_compute`], which owns the check.
    pub(crate) fn commit_compute_validated(&mut self, plan: &LineFramePlan) {
        self.submission.commit_validated(plan.frame_id());
        self.confirm_frame_resources(plan.frame_id());
    }

    /// Confirm the upload transaction and instance descriptors of one frame.
    ///
    /// Both owners compare the token themselves, so a late confirmation of an
    /// older frame closes only that frame's records and leaves the newer
    /// frame's pending work alone. The public and internal commit entries share
    /// this function so neither can drift from the other.
    fn confirm_frame_resources(&mut self, frame_id: u64) {
        let token = FrameToken::new(frame_id);
        self.uploads.borrow_mut().commit(token);
        #[cfg(feature = "experimental-depth")]
        self.commit_instances(token);
    }

    /// Restore the compute this plan had encoded into an abandoned encoder.
    ///
    /// Call this when the encoder is dropped without `Queue::submit`. The plan
    /// must belong to this renderer: a foreign plan returns
    /// [`LineError::PlanInstanceMismatch`] and leaves the pending record, the
    /// computed generation and resident resources untouched. An owned plan
    /// from an older generation may still be aborted; only a record and
    /// computed generation with the same frame id are restored/cleared, so
    /// caches from other submitted frames stay resident. A successful abort
    /// clears the plan's compute generation so a retry with the same plan
    /// encodes the passes again.
    pub fn abort_compute(&mut self, plan: &LineFramePlan) -> Result<(), LineError> {
        let pending =
            self.submission
                .abort(plan.renderer_instance(), self.instance, plan.frame_id())?;
        self.abort_frame_resources(plan.frame_id());
        if let Some(pending) = pending {
            self.invalidate_marks(&pending.dash, &pending.curves);
        }
        Ok(())
    }

    /// Abort path for a plan this renderer already validated.
    ///
    /// Internal frame entries call this on their error paths after
    /// [`Self::encode_compute_tracked`] accepted the same plan, so the owner
    /// check is a decision they already made.
    #[cfg(any(feature = "experimental-composite", feature = "experimental-depth"))]
    pub(crate) fn abort_compute_validated(&mut self, plan: &LineFramePlan) {
        self.abort_frame_resources(plan.frame_id());
        if let Some(pending) = self.submission.abort_validated(plan.frame_id()) {
            self.invalidate_marks(&pending.dash, &pending.curves);
        }
    }

    /// Abort the upload transaction and instance descriptors of one frame.
    ///
    /// Both owners compare the token themselves, so a late abort of an older
    /// frame cannot discard a newer frame's staged work.
    fn abort_frame_resources(&mut self, frame_id: u64) {
        let token = FrameToken::new(frame_id);
        self.uploads.borrow_mut().abort_frame(token);
        #[cfg(feature = "experimental-depth")]
        self.abort_instances(token);
    }

    fn encode_compute_passes(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        plan: &LineFramePlan,
        stats: &mut LineComputeStats,
        dash_marks: &mut Vec<(LineId, DashPending)>,
        curve_marks: &mut Vec<(PathId, CurvePending)>,
    ) -> Result<(), LineError> {
        if !plan.curve_items().is_empty() {
            let Self {
                curve_pipelines,
                paths,
                ..
            } = self;
            let pipelines = curve_pipelines
                .as_ref()
                .ok_or(LineError::InvalidConfiguration {
                    name: "curve pipelines",
                })?;
            for item in plan.curve_items() {
                stats.curve_compute_calls = stats.curve_compute_calls.saturating_add(1);
                if item.expansion_pending {
                    stats.curve_expansion_compute_calls =
                        stats.curve_expansion_compute_calls.saturating_add(1);
                }
                let resources = paths
                    .get_mut(&item.id)
                    .ok_or(LineError::InvalidConfiguration {
                        name: "curve resource",
                    })?;
                if let Some(pending) = resources.pending_compute() {
                    curve_marks.push((item.id, pending));
                    resources.encode_compute(encoder, pipelines)?;
                }
            }
        }
        if !plan.items().iter().any(|item| item.dash) {
            return Ok(());
        }
        let Self {
            dash_pipelines,
            lines,
            ..
        } = self;
        let pipelines = dash_pipelines
            .as_ref()
            .ok_or(LineError::InvalidConfiguration {
                name: "dash pipelines",
            })?;
        for item in plan.items() {
            if !item.dash {
                continue;
            }
            let resources =
                lines
                    .get_mut_by_id(item.id)
                    .ok_or(LineError::InvalidConfiguration {
                        name: "line resource",
                    })?;
            let dash = resources
                .dash_mut()
                .ok_or(LineError::InvalidConfiguration {
                    name: "dash resource",
                })?;
            if let Some(pending) = dash.pending_compute() {
                dash_marks.push((item.id, pending));
                if dash.encode_compute(encoder, pipelines)? {
                    stats.dash_compute_calls = stats.dash_compute_calls.saturating_add(1);
                }
            }
        }
        Ok(())
    }

    fn abort_stale_compute(&mut self, current_frame: u64) {
        if let Some(pending) = self.submission.take_stale(current_frame) {
            self.invalidate_marks(&pending.dash, &pending.curves);
        }
    }

    fn invalidate_marks(
        &mut self,
        dash_marks: &[(LineId, DashPending)],
        curve_marks: &[(PathId, CurvePending)],
    ) {
        for &(id, pending) in dash_marks {
            if let Some(resources) = self.lines.get_mut_by_id(id)
                && let Some(dash) = resources.dash_mut()
            {
                dash.abort_compute(pending);
            }
        }
        for &(id, pending) in curve_marks {
            if let Some(resources) = self.paths.get_mut(&id) {
                resources.abort_compute(pending);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn instance(raw: u64) -> LineRendererInstance {
        LineRendererInstance::from_raw(raw)
    }

    fn record(frame_id: u64) -> PendingCompute {
        PendingCompute {
            frame_id,
            dash: vec![(LineId::new(7), DashPending::Scan)],
            curves: vec![(PathId::new(9), CurvePending::Args)],
        }
    }

    #[test]
    fn foreign_commit_with_equal_frame_id_keeps_pending() {
        let mut submission = ComputeSubmission::default();
        submission.record(record(4));
        submission.mark_computed(4);
        assert!(matches!(
            submission.commit(instance(2), instance(1), 4),
            Err(LineError::PlanInstanceMismatch { .. })
        ));
        assert!(submission.same_frame_pending(4));
        assert_eq!(submission.computed_frame(), Some(4));
    }

    #[test]
    fn foreign_abort_with_equal_frame_id_keeps_pending_and_generation() {
        let mut submission = ComputeSubmission::default();
        submission.record(record(4));
        submission.mark_computed(4);
        assert!(matches!(
            submission.abort(instance(2), instance(1), 4),
            Err(LineError::PlanInstanceMismatch { .. })
        ));
        assert!(submission.same_frame_pending(4));
        assert_eq!(submission.computed_frame(), Some(4));
    }

    #[test]
    fn owned_abort_restores_then_retry_and_commit_work() {
        let owner = instance(1);
        let mut submission = ComputeSubmission::default();
        submission.record(record(4));
        submission.mark_computed(4);
        assert!(matches!(
            submission.abort(owner, owner, 4),
            Ok(Some(PendingCompute { frame_id: 4, .. }))
        ));
        assert!(!submission.same_frame_pending(4));
        assert_eq!(submission.computed_frame(), None);
        submission.record(record(4));
        submission.mark_computed(4);
        assert!(submission.commit(owner, owner, 4).is_ok());
        assert!(!submission.same_frame_pending(4));
        assert_eq!(submission.computed_frame(), Some(4));
    }

    #[test]
    fn owned_older_generation_commit_leaves_the_newer_record() {
        let owner = instance(1);
        let mut submission = ComputeSubmission::default();
        submission.record(record(5));
        submission.mark_computed(5);
        assert!(submission.commit(owner, owner, 4).is_ok());
        assert!(submission.same_frame_pending(5));
        assert_eq!(submission.computed_frame(), Some(5));
    }

    #[test]
    fn owned_older_generation_abort_restores_nothing() {
        let owner = instance(1);
        let mut submission = ComputeSubmission::default();
        submission.record(record(5));
        submission.mark_computed(5);
        assert!(matches!(submission.abort(owner, owner, 4), Ok(None)));
        assert!(submission.same_frame_pending(5));
        assert_eq!(submission.computed_frame(), Some(5));
    }
}
