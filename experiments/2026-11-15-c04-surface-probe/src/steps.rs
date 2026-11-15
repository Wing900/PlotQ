//! Phase assertions; all GPU state remains in product SurfaceRenderer.
use crate::{App, scene};
use matplotlib_gx_core::{
    model::{LineId, LineUpdate},
    render::{LineInstancing, PresentOutcome},
};
use std::{error::Error, time::Duration};
impl App {
    pub(crate) fn step(&mut self) -> Result<bool, Box<dyn Error>> {
        let phase = self.phase;
        let enter = self.entered_phase != Some(phase);
        self.entered_phase = Some(phase);
        let renderer = self.renderer.as_mut().ok_or("missing renderer")?;
        let window = self.window.as_ref().ok_or("missing window")?;
        if enter && matches!(phase, 2 | 5) {
            self.size = if phase == 2 { [640, 480] } else { [480, 320] };
            let _ = window
                .request_inner_size(winit::dpi::PhysicalSize::new(self.size[0], self.size[1]));
            renderer.resize(self.size[0], self.size[1])?;
        }
        let slots = scene::slots();
        if phase == 4 {
            renderer.resize(0, 0)?;
            let requests = scene::requests(&self.lines, self.size)?;
            let (outcome, report) = renderer.draw_frame_depth(&requests, &[], &slots)?;
            if outcome != PresentOutcome::Skipped || report.is_some() {
                return Err("suspended surface submitted".into());
            }
            self.records
                .push(serde_json::json!({"phase":phase,"suspended":true,"submitted":false}));
            return Ok(true);
        }
        if enter && phase == 7 {
            renderer.set_instancing(LineInstancing::Off);
            renderer.set_merge_points(false);
        }
        if enter && phase == 8 {
            renderer.set_instancing(LineInstancing::On);
            renderer.set_merge_points(true);
        }
        if enter && phase == 11 {
            for line in &mut self.lines {
                let mut style = line.style();
                style.color[3] = 1.;
                line.commit(LineUpdate::new(line.revisions().commit).with_style(style))?;
            }
        }
        if enter && phase == 13 {
            if !renderer.remove_line(LineId::new(1)) {
                return Err("remove missing resident line".into());
            }
        }
        if enter && phase == 15 {
            renderer.wait_for_submitted_work(Duration::from_secs(10))?;
            renderer.clear_line_resources_with_arena_reset();
        }
        if phase == 18 {
            if enter {
                for line in &self.lines {
                    if !renderer.remove_line(line.id()) {
                        return Err("remove live lease failed".into());
                    }
                }
            }
            let (outcome, _) = renderer.draw_frame_depth(&[], &[], &[])?;
            if outcome == PresentOutcome::Skipped {
                return Ok(false);
            }
            renderer.wait_for_submitted_work(Duration::from_secs(10))?;
            self.records
                .push(serde_json::json!({"phase":phase,"empty":true}));
            return Ok(true);
        }
        if phase == 19 {
            let (outcome, _) = renderer.draw_frame_depth(&[], &[], &[])?;
            if outcome == PresentOutcome::Skipped {
                return Ok(false);
            }
            renderer.wait_for_submitted_work(Duration::from_secs(10))?;
            let stats = renderer.arena_stats().ok_or("missing arena stats")?;
            if stats.live_leases != 0 || stats.retired_ranges != 0 {
                return Err(format!("retirement not drained: {stats:?}").into());
            }
            self.records.push(serde_json::json!({"phase":phase,"live_leases":stats.live_leases,"retired_ranges":stats.retired_ranges}));
            return Ok(true);
        }
        let requests = scene::requests(&self.lines, self.size)?;
        if phase == 9 {
            let outcome =
                renderer.draw_frame_composite(&requests, &[], &slots, &scene::layers())?;
            if outcome == PresentOutcome::Skipped {
                return Ok(false);
            }
            if renderer.last_composite_report().is_none() {
                return Err("missing submitted composite report".into());
            }
            self.records
                .push(serde_json::json!({"phase":phase,"route":"composite","size":self.size}));
            return Ok(true);
        }
        if phase == 11 {
            let outcome = renderer.draw_frame(&requests)?;
            if outcome == PresentOutcome::Skipped {
                return Ok(false);
            }
            self.records
                .push(serde_json::json!({"phase":phase,"route":"opaque","size":self.size}));
            return Ok(true);
        }
        let lookups = renderer.line_lookups();
        let (outcome, report) = renderer.draw_frame_depth(&requests, &[], &slots)?;
        if outcome == PresentOutcome::Skipped {
            return Ok(false);
        }
        let report = report.ok_or("submitted frame has no report")?;
        if report.present_passes != 1
            || report.color_passes != 1
            || report.resolves != 1
            || report.submits != 1
        {
            return Err(format!("wrong surface contract: {report:?}").into());
        }
        if report.target_bytes != u64::from(self.size[0]) * u64::from(self.size[1]) * 36 {
            return Err("resize attachment size mismatch".into());
        }
        let stats = renderer.last_line_stats().ok_or("missing prepare stats")?;
        if phase == 17
            && (stats.data_point_scans != 0
                || stats.point_upload_bytes != 0
                || renderer.line_lookups() != lookups)
        {
            return Err(format!("static cache not resident: {stats:?}").into());
        }
        self.records.push(
            serde_json::json!({"phase":phase,"route":"depth","size":self.size,
            "present_passes":report.present_passes,"submits":report.submits,
            "instances":report.instanced_instances,"draws":report.line_draws,
            "scans":stats.data_point_scans,"point_upload_bytes":stats.point_upload_bytes,
            "lookup_delta":renderer.line_lookups()-lookups}),
        );
        Ok(true)
    }
}
