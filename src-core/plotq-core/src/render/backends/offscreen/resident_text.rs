//! Resident text entry on the offscreen renderer.
//!
//! The resident path needs `gpu` and `text` but **not** `gpu-text`: it draws with
//! its own pipeline instead of glyphon. Keeping this file separate from
//! `text.rs` (which is gated on `gpu-text`) means a build can run the resident
//! overlay without compiling the T3 reference renderer at all.
//!
//! # One frame, one transaction
//!
//! A backend frame that draws resident text follows exactly this order, and the
//! renderer owns the object that makes it possible:
//!
//! ```text
//! prepare_resident_text(service, labels) -> FrameState   (stages uploads)
//! encode_resident_text_into(overlay, bindings, encoder)   (draws)
//! submit(encoder)                                        (one submission)
//! commit_uploads() + after_submit(queue) + recycle()      (lifecycle)
//! ```
//!
//! The renderer holds the [`ResidentText`] itself, so a caller never has to
//! create one, never has to remember `after_submit`, and cannot encode a frame
//! whose uploads were not flushed into the same command buffer. On any error the
//! frame is aborted through [`ResidentText::abort_uploads`], which parks the
//! staged bytes as recovery work instead of publishing them.

use crate::render::primitives::text::resident::{
    FlushOutcome, FrameState, OverlayBindings, OverlayError, OverlayLabel, ResidentFrameReceipt,
    ResidentText,
};
use crate::render::{OffscreenRenderer, RenderError, TARGET_FORMAT};
use crate::text::TextService;

impl OffscreenRenderer {
    /// Deliver completed callbacks and check text capacity without waiting.
    /// Shared by 2D Figure and managed 3D scene transactions before mutation.
    pub(crate) fn poll_text_submission_room(
        &mut self,
        has_labels: bool,
    ) -> Result<(), RenderError> {
        self.device
            .poll(wgpu::PollType::Poll)
            .map_err(|error| RenderError::Poll(error.to_string()))?;
        if let Some(overlay) = self.resident_text.as_mut() {
            overlay.recycle();
            if has_labels && !overlay.has_submission_room() {
                return Err(RenderError::FrameBusy);
            }
        }
        Ok(())
    }

    /// The device the renderer created.
    ///
    /// A coordinator that owns its own encoder needs the same device; this
    /// accessor keeps it from reaching into the struct.
    #[cfg(not(feature = "gpu-text"))]
    pub fn device(&self) -> &wgpu::Device {
        &self.device
    }

    /// The queue the renderer submits to.
    #[cfg(not(feature = "gpu-text"))]
    pub fn queue(&self) -> &wgpu::Queue {
        &self.queue
    }

    /// Submit one finished frame encoder and record it as the latest draw.
    ///
    /// Resident text encodes into a caller-owned encoder, so the frame still
    /// reaches the queue as one submission. This mirrors the `gpu-text`
    /// accessor of the same name; a build with both routes uses that one.
    ///
    /// # Errors
    ///
    /// [`RenderError::DeviceRequest`] when the command buffer cannot be finished
    /// or submitted.
    #[cfg(not(feature = "gpu-text"))]
    pub fn submit(&mut self, encoder: wgpu::CommandEncoder) -> Result<(), RenderError> {
        let submission = self.queue.submit([encoder.finish()]);
        self.last_draw_submission = Some(submission);
        // The encoder really reached the queue, so a prepared resident frame
        // may publish. Without this confirmation `finish_resident_text` treats
        // the frame as dropped.
        if let Some(overlay) = self.resident_text.as_mut() {
            overlay.note_submitted();
        }
        Ok(())
    }

    /// Build the resident overlay for this renderer's target.
    ///
    /// `label_capacity` bounds the label slots, `atlas_size` starts the mask
    /// atlas and `atlas_max` caps it. The overlay is created once and reused for
    /// every frame; calling this twice replaces it, which discards the atlas and
    /// is only correct after a target resize.
    ///
    /// # Errors
    ///
    /// [`RenderError::DeviceRequest`] when the device cannot hold the resources.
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
            self.width,
            self.height,
            label_capacity,
            atlas_size,
            atlas_max,
            instances_per_label,
        )
        .map_err(|error| RenderError::DeviceRequest(error.to_string()))?;
        self.resident_text = Some(overlay);
        Ok(())
    }

    /// The resident overlay, if [`Self::init_resident_text`] has run.
    pub fn resident_text(&self) -> Option<&ResidentText> {
        self.resident_text.as_ref()
    }

    /// The device this renderer owns, for a contract test driving a test hook.
    #[doc(hidden)]
    pub fn device_for_test(&self) -> &wgpu::Device {
        &self.device
    }

    /// The queue this renderer owns, for a contract test driving a test hook.
    #[doc(hidden)]
    pub fn queue_for_test(&self) -> &wgpu::Queue {
        &self.queue
    }

    /// The resident overlay, mutable.
    ///
    /// Exposed so a contract test can drive the overlay into a state the normal
    /// path only reaches under device pressure (for example an exhausted
    /// staging pool). It is not part of the frame API.
    #[doc(hidden)]
    pub fn resident_text_mut(&mut self) -> Option<&mut ResidentText> {
        self.resident_text.as_mut()
    }

    /// Prepare one resident-text frame against the renderer's target.
    ///
    /// Opens the frame's upload transaction and stages only what changed. Nothing
    /// is submitted and nothing reaches the device: call
    /// [`Self::encode_resident_text_into`] next, then [`Self::submit`].
    ///
    /// # Errors
    ///
    /// [`RenderError::DeviceRequest`] when the overlay is not initialised, and the
    /// typed [`OverlayError`] for a refused turn, a stale atlas reference or an
    /// atlas that cannot place a glyph inside its pinned set.
    pub fn prepare_resident_text(
        &mut self,
        service: &mut TextService,
        labels: &[OverlayLabel],
    ) -> Result<FrameState, OverlayError> {
        let not_initialised = || {
            OverlayError::Gpu(
                crate::render::primitives::text::resident::GpuError::Pipeline {
                    message: "resident text overlay is not initialised".into(),
                },
            )
        };
        let Some(overlay) = self.resident_text.as_mut() else {
            return Err(not_initialised());
        };
        overlay.set_target_size(self.width, self.height);
        overlay.prepare(&self.device, &self.queue, service, labels)
    }

    /// Encode the prepared resident overlay into the ordinary final target.
    ///
    /// The pass loads instead of clearing, because text composites over whatever
    /// the earlier passes wrote. This also flushes the frame's staged uploads into
    /// the same encoder, so one submission carries both the copy commands and the
    /// draw.
    pub fn encode_resident_frame(&mut self, encoder: &mut wgpu::CommandEncoder) -> FlushOutcome {
        let Some(overlay) = self.resident_text.as_mut() else {
            return FlushOutcome::Nothing;
        };
        // Parked work from an earlier abandoned frame must reach the device
        // before this frame's draw reads the buffers and atlas it targets.
        crate::render::backends::upload_recovery::encode_resident_upload_recovery(
            overlay,
            &self.queue,
            encoder,
        );
        let outcome = overlay.flush_uploads(encoder);
        let bindings = overlay.bindings(&self.device, &self.queue);
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("PlotQ resident text"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &self.resolved_view,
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

    /// Encode the prepared resident overlay into an explicit target view.
    ///
    /// Same pass and same upload flush, different attachment. A caller that
    /// renders into its own texture uses this.
    ///
    /// `bindings` is built here from the overlay, so the caller cannot hand in a
    /// bind group that names an atlas texture the overlay has since replaced.
    pub fn encode_resident_frame_to_view(
        &mut self,
        target: &wgpu::TextureView,
        encoder: &mut wgpu::CommandEncoder,
    ) -> FlushOutcome {
        let Some(overlay) = self.resident_text.as_mut() else {
            return FlushOutcome::Nothing;
        };
        // Parked work from an earlier abandoned frame must reach the device
        // before this frame's draw reads the buffers and atlas it targets.
        crate::render::backends::upload_recovery::encode_resident_upload_recovery(
            overlay,
            &self.queue,
            encoder,
        );
        let outcome = overlay.flush_uploads(encoder);
        let bindings = overlay.bindings(&self.device, &self.queue);
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("PlotQ resident text"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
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

    /// Draw a caller-owned overlay into the ordinary final target.
    ///
    /// This is the low-level entry: it does **not** flush the upload transaction
    /// and does not submit. A caller that owns an overlay (a test, or a
    /// coordinator with its own staging) uses this; a normal frame uses
    /// [`Self::prepare_resident_text`] + [`Self::encode_resident_frame`], which
    /// keep the transaction in one place.
    pub fn encode_resident_text_into(
        &self,
        overlay: &ResidentText,
        bindings: &OverlayBindings,
        encoder: &mut wgpu::CommandEncoder,
    ) {
        self.encode_resident_text_to_view(overlay, bindings, &self.resolved_view, encoder);
    }

    /// The renderer's ordinary final target view.
    ///
    /// A caller that needs to clear the target before the resident pass encodes
    /// needs the view; the pass itself only loads.
    pub fn target_view(&self) -> &wgpu::TextureView {
        &self.resolved_view
    }

    /// Draw a caller-owned overlay into an explicit target view.
    ///
    /// Same pass, no upload flush, no submit.
    pub fn encode_resident_text_to_view(
        &self,
        overlay: &ResidentText,
        bindings: &OverlayBindings,
        target: &wgpu::TextureView,
        encoder: &mut wgpu::CommandEncoder,
    ) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("PlotQ resident text"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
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
        overlay.encode(&mut pass, bindings);
    }

    /// Finish the resident-text frame after [`Self::submit`] succeeded.
    ///
    /// Commits the upload transaction, registers the completion callback and
    /// releases every earlier submission the GPU has provably finished. This is
    /// the only place the lifecycle closes, so a caller cannot half-close a frame.
    ///
    /// The receipt says whether the frame actually published. A frame whose
    /// uploads were parked (`FlushOutcome::Parked`) reports
    /// `published == false`: the caller must treat it as a dropped frame, not a
    /// drawn one, and the recovery work stays available through the overlay.
    pub fn finish_resident_text(&mut self) -> ResidentFrameReceipt {
        let Some(overlay) = self.resident_text.as_mut() else {
            return ResidentFrameReceipt::default();
        };
        let mut published = overlay.commit_uploads();
        // Refused past the in-flight ceiling: the frame is not published, since
        // its glyphs could be evicted before this submission completes.
        let id = match overlay.try_after_submit(&self.queue) {
            Ok(id) => id,
            Err(_) => {
                published = false;
                overlay.recycle();
                return ResidentFrameReceipt {
                    submission: 0,
                    published,
                    flush: overlay.last_flush(),
                };
            }
        };
        overlay.recycle();
        ResidentFrameReceipt {
            submission: id,
            published,
            flush: overlay.last_flush(),
        }
    }

    /// Abandon the resident-text frame without submitting it.
    ///
    /// Parks the staged bytes as recovery work; no logical publication happens.
    pub fn abort_resident_text(&mut self) {
        if let Some(overlay) = self.resident_text.as_mut() {
            overlay.abort_uploads();
        }
    }

    /// Bind groups for the overlay, for a caller that opens its own pass.
    ///
    /// Rebuilt from the overlay each call, so it always names the current atlas
    /// texture. A caller that encodes through the helpers above does not need it.
    pub fn resident_text_bindings(&mut self) -> Option<OverlayBindings> {
        let Some(overlay) = self.resident_text.as_mut() else {
            return None;
        };
        Some(overlay.bindings(&self.device, &self.queue))
    }
}
