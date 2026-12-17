//! Mutation while the prepare phase builds a frame plan.

use super::*;

impl LineFramePlan {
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
            planned_draws: 2 + u32::from(
                update.appearance.cap == LineCap::Round && update.cap_count > 0,
            ),
            expansion_pending: update.expansion_encoded,
        });
    }

    /// Push one prepared line's geometry for `slot`.
    ///
    /// `slot` comes from [`FramePlan::line_slot`] for the same request index.
    /// The per-artist uniform and run-id byte counts arrive later, from
    /// [`Self::set_legacy_counts`], because the frame records those writes only
    /// after the instanced decision is known.
    pub(crate) fn push_geometry(&mut self, slot: u32, id: LineId, update: LineUpdate) {
        // A culled line still owns this frame's pending GPU writes.
        if update.plan.point_count == 0 {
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
        #[cfg(feature = "experimental-depth")]
        self.uniform_spans.push(update.uniform_span);
        self.prepared[slot as usize] = Some(DrawTarget::Line(self.items.len()));
        let planned_draws = if dash.is_some() {
            1
        } else {
            update.plan.draw_calls
        };
        self.items.push(PlannedLine {
            id,
            runs: update.runs,
            run_id_bytes: 0,
            cap: update.appearance.cap,
            join: update.appearance.join,
            arc_segments: update.arc_segments,
            dash: dash.is_some(),
            planned_draws,
            #[cfg(feature = "experimental-depth")]
            instanced: update.instanced,
            #[cfg(feature = "experimental-depth")]
            batch: None,
        });
    }

    /// Record a batch-only item. Its descriptor owns addressing; no run Vec is needed.
    #[cfg(feature = "experimental-depth")]
    pub(crate) fn push_batched(
        &mut self,
        slot: u32,
        id: LineId,
        appearance: LineAppearance,
        prepared: crate::render::primitives::stroke::renderer::batch::BatchPrepared,
    ) {
        self.stats.line_count += 1;
        self.stats.point_count += 2;
        self.stats.segment_vertex_count += 12;
        self.stats.draw_calls += 1;
        self.stats.point_upload_bytes += prepared.point_bytes;
        self.stats.data_point_scans += prepared.scanned_points;
        self.uniform_spans.push(None);
        self.prepared[slot as usize] = Some(DrawTarget::Line(self.items.len()));
        self.items.push(PlannedLine {
            id,
            runs: Vec::new(),
            run_id_bytes: 0,
            cap: appearance.cap,
            join: appearance.join,
            arc_segments: 0,
            dash: false,
            planned_draws: 1,
            instanced: None,
            batch: Some(prepared.descriptor),
        });
    }

    /// Record the per-artist byte counts a slot's legacy write produced.
    ///
    /// The plan already holds the slot's geometry; the legacy pass only adds
    /// the two byte counts the skip accounting needs, so a slot the batch draws
    /// keeps a zero run-id count and reports no uniform bytes.
    pub(crate) fn set_legacy_counts(
        &mut self,
        slot: u32,
        run_id_bytes: u64,
        uniform_bytes: u64,
    ) -> Result<(), LineError> {
        let Some(DrawTarget::Line(index)) = self.prepared(slot) else {
            return Ok(());
        };
        let Some(item) = self.items.get_mut(index) else {
            return Ok(());
        };
        item.run_id_bytes = run_id_bytes;
        self.stats.run_id_upload_bytes += run_id_bytes;
        self.stats.uniform_upload_bytes += uniform_bytes;
        Ok(())
    }

    /// Account for the per-artist writes an instanced batch replaced.
    ///
    /// Called instead of the legacy pass for every slot the batch draws, so the
    /// skipped byte total still reports what the skip saved even though the
    /// writes were never recorded.
    #[cfg(feature = "experimental-depth")]
    pub(crate) fn note_skipped_instanced(&mut self) {
        self.stats.skipped_bytes = 0;
        if !self.draws_any_instanced() {
            return;
        }
        let mut skipped_bytes = 0_u64;
        for (index, item) in self.items.iter().enumerate() {
            if item.instanced.is_none() && item.batch.is_none() {
                continue;
            }
            if let Some(span) = self.uniform_spans.get(index).and_then(Option::as_ref)
                && span.written
            {
                skipped_bytes = skipped_bytes.saturating_add(span.len);
            }
            skipped_bytes = skipped_bytes.saturating_add(item.run_id_bytes);
        }
        self.stats.skipped_bytes = skipped_bytes;
    }
}
