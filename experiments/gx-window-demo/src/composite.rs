//! Window smoke test for the experimental transparent composite route.
//!
//! `--composite N` presents N frames through
//! `SurfaceRenderer::draw_frame_composite` and then exits. The window keeps the
//! ordinary display contract: one command buffer, one submit, one
//! `Queue::present`, and no pixel readback. Image verification belongs to the
//! offscreen entry, which reads the encoded scene back explicitly.

use std::error::Error;
use std::time::{Duration, Instant};

use matplotlib_gx_core::draw::frame::{FrameSlot, FrameTarget};
use matplotlib_gx_core::model::{Line2D, LineData, LineId, LineStyle};
use matplotlib_gx_core::render::composite::{LayerPaint, Paint, Srgba8};
use matplotlib_gx_core::render::line::{
    LineAppearance, LineCap, LineDash, LineJoin, LineRenderRequest, LineView,
};
use matplotlib_gx_core::render::{PresentOutcome, SurfaceRenderer};

use super::sample_pair;

const BLUE: Srgba8 = Srgba8 {
    r: 31,
    g: 119,
    b: 180,
    a: 255,
};
const RED: Srgba8 = Srgba8 {
    r: 214,
    g: 39,
    b: 40,
    a: 255,
};
const BLUE_RGBA: [f32; 4] = [31.0 / 255.0, 119.0 / 255.0, 180.0 / 255.0, 1.0];
const RED_RGBA: [f32; 4] = [214.0 / 255.0, 39.0 / 255.0, 40.0 / 255.0, 1.0];

/// Two translucent artists, one solid and one dashed, for the window route.
pub struct CompositeDemo {
    solid: Line2D,
    dashed: Line2D,
    dash: LineDash,
    target_frames: u64,
    submitted: u64,
    started: Instant,
}

impl CompositeDemo {
    pub fn new(point_count: usize, target_frames: u64) -> Result<Self, Box<dyn Error>> {
        let solid = Line2D::new(
            LineId::new(11),
            LineData::from_points(sample_pair(0.0, point_count)),
            LineStyle {
                color: BLUE_RGBA,
                width_points: 6.0,
                visible: true,
            },
        )?;
        let dashed = Line2D::new(
            LineId::new(12),
            LineData::from_points(sample_pair(1.0, point_count)),
            LineStyle {
                color: RED_RGBA,
                width_points: 3.0,
                visible: true,
            },
        )?;
        let dash = LineDash::new(&[6.0, 3.0], 0.0, LineCap::Round, LineJoin::Round, 4.0)?;
        Ok(Self {
            solid,
            dashed,
            dash,
            target_frames,
            submitted: 0,
            started: Instant::now(),
        })
    }

    /// Draw and present one composite frame. Returns `true` when the target
    /// frame count has been presented.
    pub fn render(
        &mut self,
        renderer: &mut SurfaceRenderer<'_>,
        view: LineView,
    ) -> Result<bool, Box<dyn Error>> {
        if self.started.elapsed() > Duration::from_secs(60) {
            println!(
                "composite window smoke: deadline reached after {} submitted frame(s)",
                self.submitted
            );
            return Ok(true);
        }
        let requests = [
            LineRenderRequest {
                line: &self.solid,
                view,
                appearance: LineAppearance::default(),
                dash: None,
            },
            LineRenderRequest {
                line: &self.dashed,
                view,
                appearance: LineAppearance::default(),
                dash: Some(self.dash),
            },
        ];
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
                target: FrameTarget::Line(1),
                zorder: 2.0,
                insertion_index: 1,
                clip: None,
            },
        ];
        let layers = [
            LayerPaint {
                slot: 0,
                paint: Paint::Color(BLUE),
                alpha: Some(0.55),
            },
            LayerPaint {
                slot: 1,
                paint: Paint::Color(RED),
                alpha: Some(0.35),
            },
        ];
        match renderer.draw_frame_composite(&requests, &[], &slots, &layers)? {
            PresentOutcome::Submitted => {
                self.submitted += 1;
                let report = renderer.last_composite_report();
                println!(
                    "composite frame {} submitted: scene_passes={} coverage_draws={} layers_drawn={} layers_skipped={} readback=no",
                    self.submitted,
                    report.map_or(0, |value| value.scene_passes),
                    report.map_or(0, |value| value.planned_coverage_draws),
                    report.map_or(0, |value| value.composite.layers_drawn),
                    report.map_or(0, |value| value.composite.layers_skipped),
                );
                Ok(self.submitted >= self.target_frames)
            }
            PresentOutcome::Skipped => {
                println!("composite frame skipped by surface");
                Ok(false)
            }
        }
    }
}
