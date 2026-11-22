//! Resident (non-glyphon) text on the window surface.
//!
//! Same overlay, same upload transaction, same lifecycle as the offscreen
//! entry; only the attachment differs. The surface path has one extra rule the
//! offscreen path does not: the frame texture is acquired by the caller's draw
//! call, so the overlay can only be *prepared* before acquisition and must be
//! *encoded* into the acquired view. That is why this file separates
//! [`SurfaceRenderer::prepare_resident_text`] from
//! [`SurfaceRenderer::encode_resident_text`].
//!
//! ```text
//! prepare_resident_text(service, labels) -> FrameState   (stages, no device writes)
//! ... acquire the frame texture, clear it, draw the scene ...
//! encode_resident_text(&view, &mut encoder)              (flush + draw)
//! queue.submit(...) ; finish_resident_text() ; present
//! ```
//!
//! A frame that fails or is skipped calls [`SurfaceRenderer::abort_resident_text`],
//! which parks the staged bytes as recovery work instead of publishing a frame
//! that never reached the GPU.

use crate::render::primitives::text::resident::{
    FlushOutcome, FrameState, OverlayError, OverlayLabel, ResidentFrameReceipt, ResidentText,
};
use crate::render::{RenderError, SurfaceRenderer, TARGET_FORMAT};
use crate::text::TextService;

impl SurfaceRenderer<'_> {
    /// Build the resident overlay for the window's current size.
    ///
    /// Call once before drawing nonempty labels. Resizing retains the overlay.
    ///
    /// # Errors
    ///
    /// [`RenderError::Surface`] when the device cannot hold the resources.
    pub fn init_resident_text(
        &mut self,
        label_capacity: u32,
        atlas_size: u32,
        atlas_max: u32,
        instances_per_label: usize,
    ) -> Result<(), RenderError> {
        let overlay = ResidentText::new(
            &self.device,
            TARGET_FORMAT,
            self.config.width,
            self.config.height,
            label_capacity,
            atlas_size,
            atlas_max,
            instances_per_label,
        )
        .map_err(|error| RenderError::Surface(error.to_string()))?;
        self.resident_text = Some(overlay);
        Ok(())
    }

    /// The resident overlay, if [`Self::init_resident_text`] has run.
    pub fn resident_text(&self) -> Option<&ResidentText> {
        self.resident_text.as_ref()
    }

    /// The device this renderer was created with.
    ///
    /// Exposed for contract tests that need to drive a test hook; a product
    /// caller already owns the device it passed to `new`.
    #[doc(hidden)]
    pub fn device_for_test(&self) -> &wgpu::Device {
        &self.device
    }

    /// The queue this renderer was created with.
    #[doc(hidden)]
    pub fn queue_for_test(&self) -> &wgpu::Queue {
        &self.queue
    }

    /// The resident overlay, mutable.
    ///
    /// Exposed so a contract test can drive the overlay into a state the normal
    /// path only reaches under device pressure (for example an exhausted
    /// staging pool). It is not part of the frame API: nothing here keeps the
    /// frame transaction consistent, so calling it mid-frame is the caller's
    /// problem.
    #[doc(hidden)]
    pub fn resident_text_mut(&mut self) -> Option<&mut ResidentText> {
        self.resident_text.as_mut()
    }

    /// Prepare one resident-text frame; nothing is submitted or acquired.
    ///
    /// # Errors
    ///
    /// [`OverlayError`] for a refused turn, a stale reference or an atlas that
    /// cannot place a glyph inside the pinned set.
    pub fn prepare_resident_text(
        &mut self,
        service: &mut TextService,
        labels: &[OverlayLabel],
    ) -> Result<FrameState, OverlayError> {
        let Some(overlay) = self.resident_text.as_mut() else {
            return Err(OverlayError::Gpu(
                crate::render::primitives::text::resident::GpuError::Pipeline {
                    message: "resident text overlay is not initialised".into(),
                },
            ));
        };
        overlay.set_target_size(self.config.width, self.config.height);
        overlay.prepare(&self.device, &self.queue, service, labels)
    }

    /// Flush the prepared frame's uploads and draw into the acquired view.
    ///
    /// The pass loads, because the scene passes have already written the window
    /// image. Call this before the frame's single `queue.submit`.
    pub fn encode_resident_text(
        &mut self,
        view: &wgpu::TextureView,
        encoder: &mut wgpu::CommandEncoder,
    ) -> FlushOutcome {
        let Some(overlay) = self.resident_text.as_mut() else {
            return FlushOutcome::Nothing;
        };
        Self::encode_resident_overlay(overlay, &self.device, &self.queue, view, encoder, false)
    }

    pub(super) fn encode_resident_overlay(
        overlay: &mut ResidentText,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        view: &wgpu::TextureView,
        encoder: &mut wgpu::CommandEncoder,
        require_uploads: bool,
    ) -> FlushOutcome {
        // Parked work from an earlier abandoned frame must reach the device
        // before this frame's draw reads the buffers and atlas it targets.
        // Encoding it into the same encoder puts those copies first.
        crate::render::backends::upload_recovery::encode_resident_upload_recovery(
            overlay, queue, encoder,
        );
        let outcome = overlay.flush_uploads(encoder);
        if require_uploads && !outcome.is_encoded() {
            return outcome;
        }
        let bindings = overlay.bindings(device, queue);
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("GX window resident text"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        overlay.encode(&mut pass, &bindings);
        outcome
    }
    /// Confirm the submission that carries this frame, then close it.
    ///
    /// Call after `queue.submit` and before present. The surface renderer owns
    /// the submit, so it is the only side that can confirm it: `note_submitted`
    /// is what makes `commit_uploads` willing to publish. Without it every
    /// surface frame would be treated as a dropped encoder and refuse to
    /// publish, so the overlay would restage from scratch forever.
    ///
    /// Commits the upload transaction, records the receipt, registers the
    /// completion callback and releases provably finished submissions.
    pub fn finish_resident_text(&mut self) -> ResidentFrameReceipt {
        let Some(overlay) = self.resident_text.as_mut() else {
            self.last_resident_receipt = None;
            return ResidentFrameReceipt::default();
        };
        let receipt = Self::finish_resident_overlay(overlay, &self.queue);
        self.last_resident_receipt = Some(receipt);
        receipt
    }

    pub(super) fn finish_resident_overlay(
        overlay: &mut ResidentText,
        queue: &wgpu::Queue,
    ) -> ResidentFrameReceipt {
        overlay.note_submitted();
        let mut published = overlay.commit_uploads();
        // A submission past the in-flight ceiling is refused. The frame was
        // drawn but cannot be pinned, so it is not published: reporting it as
        // published would hand the caller a frame whose glyphs may be evicted
        // before it is sampled. The next frame retries after `recycle` has
        // released a completed batch.
        let id = match overlay.try_after_submit(queue) {
            Ok(id) => Some(id),
            Err(_) => {
                published = false;
                None
            }
        };
        let id = id.unwrap_or(0);
        overlay.recycle();
        ResidentFrameReceipt {
            submission: id,
            published,
            flush: overlay.last_flush(),
        }
    }

    /// Logical glyph row rewrites and descriptor bytes staged by the last draw.
    #[cfg(feature = "test-hooks")]
    #[doc(hidden)]
    pub fn resident_frame_work_for_test(&self) -> Option<(usize, u64)> {
        self.last_resident_frame_work
    }

    /// The receipt of the most recent finished resident frame.
    ///
    /// `None` before the first frame, and after a frame that never reached
    /// `finish` (a skip or a failure). `Some(receipt)` reports whether that
    /// frame published, which `PresentOutcome` alone cannot say: a parked
    /// upload submits and presents, but does not draw this frame's bytes.
    pub fn last_resident_receipt(&self) -> Option<ResidentFrameReceipt> {
        self.last_resident_receipt
    }

    /// Abandon a prepared resident-text frame that never reached the GPU.
    pub fn abort_resident_text(&mut self) {
        // A frame that never finished has no receipt; keeping the previous one
        // would report a draw that this frame did not make.
        self.last_resident_receipt = None;
        if let Some(overlay) = self.resident_text.as_mut() {
            overlay.abort_uploads();
        }
    }

    /// Re-size the resident overlay after a window resize.
    ///
    /// The atlas and its slots survive: only the target size the shader maps GX
    /// pixels through changes. A frame prepared before a resize must be aborted
    /// (or already finished) before this runs.
    pub fn resize_resident_text(&mut self, width: u32, height: u32) {
        if let Some(overlay) = self.resident_text.as_mut() {
            overlay.set_target_size(width, height);
        }
    }
}
