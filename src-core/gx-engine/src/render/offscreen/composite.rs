//! Opt-in transparent offscreen frame and explicit scene export (C04,
//! experimental).
//!
//! [`OffscreenRenderer::draw_frame_composite`] is the only offscreen entry that
//! accepts translucent artists. It prepares one experimental frame, encodes its
//! compute work, then lets
//! [`crate::render::composite::TransparentFrameExecutor`] run the ordered
//! coverage/composite passes into the executor's own encoded scene. The ordinary
//! `draw_frame_ordered` path still clears and draws the resolved MSAA target and
//! performs no coverage pass.
//!
//! [`OffscreenRenderer::export_composite_scene`] is a separate explicit
//! readback: it copies the encoded scene, waits for the map, strips the 256-byte
//! row alignment and converts the stored bytes to straight RGBA8. Neither draw
//! nor window presentation reads pixels back.
//!
//! A frame is exportable only after its command buffer reached `Queue::submit`.
//! The executor records the submitted scene generation, so a scene that was
//! replaced by a failed frame is rejected instead of being exported blank.
//!
//! If a frame fails after its compute was encoded, the entry aborts the compute
//! marks before returning and the encoder is dropped without submission, so the
//! next frame with the same revisions re-encodes those passes.

use std::sync::mpsc;
use std::time::Duration;

use crate::draw::frame::FrameSlot;
use crate::render::composite::{
    Background, ExecutorTarget, FrameReport, LayerPaint, SceneExportMode, build_plan,
    coverage_sources, ensure_executor, export_straight_rgba, schedule_geometry,
};
use crate::render::line::{CurveRenderRequest, LineRenderRequest, LineTargetInfo};
use crate::render::{OffscreenRenderer, RenderError, RenderImage};

/// Test-only abort point for a frame that already encoded its compute work.
///
/// The failure branch under test sits between
/// `LineRenderer::encode_compute_tracked` and `Queue::submit`: the frame's
/// compute marks must be aborted and its encoder dropped, and the next frame
/// with the same revisions must re-encode those passes. No release build
/// contains this switch.
#[cfg(test)]
mod abort_probe {
    use std::cell::Cell;

    thread_local! {
        static ARMED: Cell<bool> = const { Cell::new(false) };
    }

    pub(super) fn arm() {
        ARMED.with(|armed| armed.set(true));
    }

    pub(super) fn take() -> bool {
        ARMED.with(|armed| armed.replace(false))
    }
}

impl OffscreenRenderer {
    /// Draw one experimental transparent frame into the executor scene.
    ///
    /// `layers` supplies one [`LayerPaint`] per frame slot, in any order. The
    /// geometry kind, clip and prepared draw count come from the prepared frame;
    /// a slot with no prepared geometry is planned as `Paint::None` and performs
    /// no pass. The frame uses the same `LineRenderer`, resident buffers and
    /// frame order as the opaque route, and submits one command buffer.
    ///
    /// This entry is compiled only with `experimental-composite`. The ordinary
    /// opaque path remains [`crate::render::OffscreenRenderer::draw_frame_ordered`].
    ///
    /// # Errors
    ///
    /// [`RenderError::Line`] for prepare/compute/stage failures,
    /// [`RenderError::Composite`] for plan, coverage, scene or executor
    /// failures. No pixel is read back and no GPU wait is performed.
    pub fn draw_frame_composite(
        &mut self,
        lines: &[LineRenderRequest<'_>],
        paths: &[CurveRenderRequest<'_>],
        slots: &[FrameSlot],
        layers: &[LayerPaint],
        background: Background,
    ) -> Result<FrameReport, RenderError> {
        // A failed frame must not leave an older report looking like the result
        // of this draw. The report is published only after submission.
        self.last_composite_report = None;
        let target = LineTargetInfo {
            width: self.width,
            height: self.height,
            sample_count: self.info.sample_count,
        };
        let frame = self.line.prepare_frame_experimental(
            &self.device,
            &self.queue,
            target,
            lines,
            paths,
            slots,
        )?;
        self.last_line_stats = Some(frame.stats());

        let plan = build_plan(&frame, layers, background)?;
        // Executor creation and target validation happen before compute. The
        // frame-local sources borrow the renderer, so they are built after the
        // compute encode; any failure below aborts this frame's compute marks.
        let executor = ensure_executor(
            &mut self.composite,
            &self.device,
            &self.line,
            ExecutorTarget {
                width: self.width,
                height: self.height,
                sample_count: self.info.sample_count,
                background,
            },
            &frame,
        )?;
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("GX C04 offscreen composite encoder"),
            });
        self.line.encode_compute_tracked(&mut encoder, &frame)?;
        #[cfg(test)]
        if abort_probe::take() {
            self.line.abort_compute_validated(&frame);
            return Err(RenderError::Composite(
                crate::render::composite::FrameError::InjectedAfterCompute,
            ));
        }
        let stages = match self.line.coverage_stages(executor.coverage_pipelines()) {
            Ok(stages) => stages,
            Err(error) => {
                self.line.abort_compute_validated(&frame);
                return Err(RenderError::Line(error));
            }
        };
        let sources = coverage_sources(&self.line, &frame, &stages, plan.entries().len());
        let geometry = match schedule_geometry(&plan, &frame, &sources, frame.clip_target()) {
            Ok(geometry) => geometry,
            Err(error) => {
                drop(sources);
                drop(stages);
                self.line.abort_compute_validated(&frame);
                return Err(RenderError::Composite(error));
            }
        };
        let report = match executor.encode_frame(
            &self.device,
            &self.queue,
            &mut encoder,
            frame.ordered_slots(),
            &plan,
            &geometry,
        ) {
            Ok(report) => report,
            Err(error) => {
                drop(geometry);
                drop(sources);
                drop(stages);
                self.line.abort_compute_validated(&frame);
                return Err(RenderError::Composite(error));
            }
        };
        drop(geometry);
        drop(sources);
        drop(stages);
        let submission = self.queue.submit([encoder.finish()]);
        self.line.commit_submission_validated(&self.queue, &frame);
        executor.mark_submitted();
        self.last_draw_submission = Some(submission);
        self.last_composite_report = Some(report);
        // The opaque frame statistics describe the resolved target, which this
        // entry did not encode. Clearing them keeps a stale frame from being
        // reported as the latest work.
        self.last_frame_stats = None;
        Ok(report)
    }

    /// Copy the encoded composite scene and return straight RGBA8 bytes.
    ///
    /// This is an explicit verification/export entry, not part of the draw
    /// path. It allocates a staging buffer, submits the copy, waits up to 10 s
    /// for the map, and applies [`SceneExportMode::for_background`] to the stored
    /// encoded values. A transparent background is demultiplied in the encoded
    /// domain; an opaque background is copied after checking every alpha byte.
    ///
    /// # Errors
    ///
    /// [`RenderError::NoCompositeFrame`] before any composite frame was
    /// submitted for the current scene, including after a failed frame that
    /// replaced it, [`RenderError::Readback`] / [`RenderError::Poll`] for copy
    /// or map failures, and [`RenderError::Export`] for the conversion.
    pub fn export_composite_scene(&mut self) -> Result<RenderImage, RenderError> {
        let (width, height, mode, texture) = {
            let executor = self
                .composite
                .as_ref()
                .ok_or(RenderError::NoCompositeFrame)?;
            if !executor.scene_submitted() {
                return Err(RenderError::NoCompositeFrame);
            }
            let texture = executor
                .scene_texture()
                .cloned()
                .ok_or(RenderError::NoCompositeFrame)?;
            (
                executor.width(),
                executor.height(),
                SceneExportMode::for_background(executor.background()),
                texture,
            )
        };
        let unpadded = width as usize * 4;
        let padded = unpadded
            .checked_add(255)
            .ok_or_else(|| RenderError::Readback("scene row size overflow".into()))?
            / 256
            * 256;
        let size = (padded as u64)
            .checked_mul(u64::from(height))
            .ok_or_else(|| RenderError::Readback("scene buffer size overflow".into()))?;
        let staging = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("GX C04 scene export staging"),
            size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("GX C04 scene export encoder"),
            });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &staging,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded as u32),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        let submission = self.queue.submit([encoder.finish()]);
        let (sender, receiver) = mpsc::channel();
        staging
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                let _ = sender.send(result);
            });
        self.device
            .poll(wgpu::PollType::Wait {
                submission_index: Some(submission),
                timeout: Some(Duration::from_secs(10)),
            })
            .map_err(|error| RenderError::Poll(error.to_string()))?;
        receiver
            .recv_timeout(Duration::from_secs(10))
            .map_err(|error| RenderError::Readback(error.to_string()))?
            .map_err(|error| RenderError::Readback(error.to_string()))?;

        let view = staging
            .slice(..)
            .get_mapped_range()
            .map_err(|error| RenderError::Readback(error.to_string()))?;
        let mut encoded = Vec::with_capacity(unpadded * height as usize);
        for row in view.chunks_exact(padded).take(height as usize) {
            encoded.extend_from_slice(&row[..unpadded]);
        }
        drop(view);
        staging.unmap();

        Ok(RenderImage {
            width,
            height,
            rgba: export_straight_rgba(width, height, &encoded, mode)?,
        })
    }

    /// Report of the most recent experimental composite frame.
    pub fn last_composite_report(&self) -> Option<FrameReport> {
        self.last_composite_report
    }
}

#[cfg(test)]
mod tests {
    use super::OffscreenRenderer;
    use super::abort_probe;
    use crate::draw::frame::{FrameSlot, FrameTarget};
    use crate::model::{
        Line2D, LineData, LineId, LineStyle, Path2D, PathCommand, PathData, PathId,
    };
    use crate::render::composite::{
        Background, FrameError, FrameReport, LayerPaint, Paint, Srgba8,
    };
    use crate::render::line::{
        CurveLimits, CurveRenderRequest, CurveTolerance, LineAppearance, LineCap, LineDash,
        LineJoin, LineRenderRequest, LineView,
    };
    use crate::render::{Antialiasing, RenderError, RendererConfig};

    const TEST_WIDTH: u32 = 160;
    const TEST_HEIGHT: u32 = 120;

    fn test_renderer() -> Result<OffscreenRenderer, Box<dyn std::error::Error>> {
        Ok(OffscreenRenderer::new(RendererConfig {
            width: TEST_WIDTH,
            height: TEST_HEIGHT,
            background_srgb8: [255, 255, 255, 255],
            antialiasing: Antialiasing::Msaa4,
            ..RendererConfig::default()
        })?)
    }

    fn test_view() -> Result<LineView, Box<dyn std::error::Error>> {
        Ok(LineView::from_ranges(
            [0.0, f64::from(TEST_WIDTH)],
            [0.0, f64::from(TEST_HEIGHT)],
            [f64::from(TEST_WIDTH), f64::from(TEST_HEIGHT)],
            100.0,
        )?)
    }

    fn test_line(
        id: u64,
        points: &[[f64; 2]],
        width: f64,
        color: [f32; 4],
    ) -> Result<Line2D, Box<dyn std::error::Error>> {
        Ok(Line2D::new(
            LineId::new(id),
            LineData::from_points(points.to_vec()),
            LineStyle {
                color,
                width_points: width,
                visible: true,
            },
        )?)
    }

    /// One frame with a solid line, a dashed line and a cubic path. Both the
    /// dash render stage and the curve expansion stage encode compute work, so
    /// an abort after `encode_compute_tracked` covers both tracks.
    struct SceneFrame {
        solid: Line2D,
        dashed: Line2D,
        curve: Path2D,
        dash: LineDash,
        slots: Vec<FrameSlot>,
        layers: Vec<LayerPaint>,
        view: LineView,
    }

    impl SceneFrame {
        fn new(
            solid_points: &[[f64; 2]],
            pattern: &[f64],
            offset: f64,
            cubic: [[f64; 2]; 3],
        ) -> Result<Self, Box<dyn std::error::Error>> {
            let solid = test_line(1, solid_points, 4.0, [0.84, 0.15, 0.16, 1.0])?;
            let dashed = test_line(
                2,
                &[[16.0, 84.0], [144.0, 84.0]],
                5.0,
                [0.12, 0.47, 0.71, 1.0],
            )?;
            let dash = LineDash::new(pattern, offset, LineCap::Round, LineJoin::Round, 4.0)?;
            let curve = Path2D::new(
                PathId::new(3),
                PathData::new(vec![
                    PathCommand::MoveTo(cubic[0]),
                    PathCommand::CubicTo {
                        control1: cubic[1],
                        control2: cubic[2],
                        to: [144.0, 40.0],
                    },
                ])?,
                LineStyle {
                    color: [0.17, 0.63, 0.17, 1.0],
                    width_points: 4.0,
                    visible: true,
                },
            )?;
            let slots = vec![
                FrameSlot {
                    slot: 0,
                    target: FrameTarget::Line(0),
                    zorder: 0.0,
                    insertion_index: 0,
                    clip: None,
                },
                FrameSlot {
                    slot: 1,
                    target: FrameTarget::Line(1),
                    zorder: 1.0,
                    insertion_index: 1,
                    clip: None,
                },
                FrameSlot {
                    slot: 2,
                    target: FrameTarget::Path(0),
                    zorder: 2.0,
                    insertion_index: 2,
                    clip: None,
                },
            ];
            let layers = vec![
                LayerPaint {
                    slot: 0,
                    paint: Paint::Color(Srgba8 {
                        r: 214,
                        g: 39,
                        b: 40,
                        a: 255,
                    }),
                    alpha: None,
                },
                LayerPaint {
                    slot: 1,
                    paint: Paint::Color(Srgba8 {
                        r: 31,
                        g: 119,
                        b: 180,
                        a: 255,
                    }),
                    alpha: Some(0.55),
                },
                LayerPaint {
                    slot: 2,
                    paint: Paint::Color(Srgba8 {
                        r: 44,
                        g: 160,
                        b: 44,
                        a: 255,
                    }),
                    alpha: Some(0.7),
                },
            ];
            Ok(Self {
                solid,
                dashed,
                curve,
                dash,
                slots,
                layers,
                view: test_view()?,
            })
        }

        fn draw(&self, renderer: &mut OffscreenRenderer) -> Result<FrameReport, RenderError> {
            let lines = [
                LineRenderRequest {
                    line: &self.solid,
                    view: self.view,
                    appearance: LineAppearance::default(),
                    dash: None,
                },
                LineRenderRequest {
                    line: &self.dashed,
                    view: self.view,
                    appearance: LineAppearance::default(),
                    dash: Some(self.dash),
                },
            ];
            let paths = [CurveRenderRequest {
                path: &self.curve,
                view: self.view,
                appearance: LineAppearance::default(),
                tolerance: CurveTolerance::default(),
                limits: CurveLimits::default(),
                dash: None,
            }];
            renderer.draw_frame_composite(
                &lines,
                &paths,
                &self.slots,
                &self.layers,
                Background::WHITE,
            )
        }
    }

    fn export(renderer: &mut OffscreenRenderer) -> Result<Vec<u8>, RenderError> {
        Ok(renderer.export_composite_scene()?.rgba)
    }

    fn inked(bytes: &[u8]) -> usize {
        bytes
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|pixel| pixel[0] != 255 || pixel[1] != 255 || pixel[2] != 255)
            .count()
    }

    fn assert_same(actual: &[u8], expected: &[u8], label: &str) {
        assert_eq!(actual.len(), expected.len(), "{label}: byte length");
        let differing = actual
            .iter()
            .zip(expected)
            .filter(|(left, right)| left != right)
            .count();
        assert_eq!(differing, 0, "{label}: {differing} bytes differ");
        assert!(inked(actual) > 0, "{label}: exported frame is blank");
    }

    #[test]
    #[ignore = "requires DX12 hardware; run with --ignored"]
    fn abort_after_compute_retries_dash_and_curve_to_the_control_image()
    -> Result<(), Box<dyn std::error::Error>> {
        let first = SceneFrame::new(
            &[[16.0, 20.0], [144.0, 20.0]],
            &[6.0, 3.0],
            0.0,
            [[60.0, 10.0], [100.0, 70.0], [144.0, 70.0]],
        )?;
        // The update changes the solid points, the dash pattern/offset and the
        // curve controls, so dash and curve compute must be re-encoded.
        let update = SceneFrame::new(
            &[[16.0, 20.0], [96.0, 44.0]],
            &[4.0, 2.0],
            1.5,
            [[40.0, 60.0], [90.0, 10.0], [144.0, 30.0]],
        )?;

        let mut control = test_renderer()?;
        first.draw(&mut control)?;
        let control_first = export(&mut control)?;
        update.draw(&mut control)?;
        let control_update = export(&mut control)?;
        let changed = control_first
            .iter()
            .zip(&control_update)
            .filter(|(left, right)| left != right)
            .count();
        assert!(changed > 0, "the update frame must change pixels");

        let mut subject = test_renderer()?;
        abort_probe::arm();
        let refused = first.draw(&mut subject);
        assert!(
            matches!(
                refused,
                Err(RenderError::Composite(FrameError::InjectedAfterCompute))
            ),
            "{refused:?}"
        );
        assert!(subject.last_composite_report().is_none());
        assert!(
            matches!(
                subject.export_composite_scene(),
                Err(RenderError::NoCompositeFrame)
            ),
            "a frame aborted before submission must not export"
        );

        first.draw(&mut subject)?;
        assert_same(&export(&mut subject)?, &control_first, "first-frame retry");

        abort_probe::arm();
        let refused = update.draw(&mut subject);
        assert!(
            matches!(
                refused,
                Err(RenderError::Composite(FrameError::InjectedAfterCompute))
            ),
            "{refused:?}"
        );
        assert!(subject.last_composite_report().is_none());
        // The aborted update never reached the scene, so the last submitted
        // first frame is still what export returns.
        assert_same(
            &export(&mut subject)?,
            &control_first,
            "resident scene after aborted update",
        );

        update.draw(&mut subject)?;
        assert_same(
            &export(&mut subject)?,
            &control_update,
            "update-frame retry",
        );
        Ok(())
    }
}
