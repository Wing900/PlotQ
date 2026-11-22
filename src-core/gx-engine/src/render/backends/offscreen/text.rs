//! Text overlay entry on the offscreen renderer.
//!
//! Two targets can carry text, and both are the same final colour result this
//! crate resolves into:
//!
//! - the ordinary sRGB resolve (`TARGET_FORMAT`, `Rgba8UnormSrgb`), which the
//!   legacy line pass writes;
//! - the ordered depth route's resolve (`Rgba8Unorm`, sRGB-encoded
//!   **premultiplied** bytes), which the depth pass writes.
//!
//! [`OffscreenRenderer::draw_text_overlay`] keeps the historical convenience
//! shape: it creates an encoder, encodes one pass and submits. The
//! frame-coordinator entries ([`OffscreenRenderer::encode_text_overlay_into`]
//! and [`OffscreenRenderer::encode_text_overlay_into_depth`]) borrow the
//! caller's encoder and never submit, so a frame reaches the queue as one
//! command buffer with text inside it. [`OffscreenRenderer::
//! draw_frame_depth_with_text`] is the entry that runs that whole transaction
//! for a depth frame.
//!
//! # One target per resource set
//!
//! glyphon's atlas is created for one texture format. Text drawn into the sRGB
//! resolve and text drawn into the depth resolve therefore need two resource
//! sets; the renderer owns both and builds each on first use.

use crate::render::{
    OffscreenRenderer, RenderError, TARGET_FORMAT,
    primitives::text::{
        TextAreaSpec, TextBatchRequest, TextBatchTransaction, TextOverlay, TextRenderStats,
        TextResources,
    },
};
use crate::text::TextService;

impl OffscreenRenderer {
    /// Prepare one identified text batch against the ordinary final target.
    pub fn prepare_text_batch(
        &mut self,
        service: &mut TextService,
        request: TextBatchRequest,
    ) -> Result<TextBatchTransaction, RenderError> {
        let resources = self.text.as_mut().ok_or_else(|| {
            RenderError::DeviceRequest("text resources are not initialized".to_string())
        })?;
        let mut transaction = TextBatchTransaction::new(request);
        transaction.prepare(resources, service, &self.device, &self.queue)?;
        Ok(transaction)
    }

    /// Prepare one identified text batch against the ordered depth target.
    #[cfg(feature = "experimental-depth")]
    pub fn prepare_depth_text_batch(
        &mut self,
        service: &mut TextService,
        request: TextBatchRequest,
    ) -> Result<TextBatchTransaction, RenderError> {
        let resources = self.depth_text.as_mut().ok_or_else(|| {
            RenderError::DeviceRequest("depth text resources are not initialized".to_string())
        })?;
        let mut transaction = TextBatchTransaction::new(request);
        transaction.prepare(resources, service, &self.device, &self.queue)?;
        Ok(transaction)
    }

    /// Encode an identified batch into the ordinary final target.
    pub fn encode_text_batch_into(
        &self,
        transaction: &mut TextBatchTransaction,
        encoder: &mut wgpu::CommandEncoder,
    ) -> Result<(), RenderError> {
        let resources = self.text.as_ref().ok_or_else(|| {
            RenderError::DeviceRequest("text resources are not initialized".to_string())
        })?;
        transaction.encode_into(resources, encoder, &self.resolved_view)?;
        Ok(())
    }

    /// Encode an identified batch into the ordered depth final target.
    #[cfg(feature = "experimental-depth")]
    pub fn encode_depth_text_batch_into(
        &self,
        transaction: &mut TextBatchTransaction,
        encoder: &mut wgpu::CommandEncoder,
    ) -> Result<(), RenderError> {
        if !self.depth_frame_encoded {
            return Err(RenderError::NoDepthFrame);
        }
        let route = self.depth.as_ref().ok_or(RenderError::NoDepthFrame)?;
        let resources = self.depth_text.as_ref().ok_or_else(|| {
            RenderError::DeviceRequest("depth text resources are not initialized".to_string())
        })?;
        transaction.encode_into(resources, encoder, route.resolved_view())?;
        Ok(())
    }

    /// Create the glyphon resources for the ordinary sRGB target.
    ///
    /// Idempotent: a second call keeps the existing resources. Call it once
    /// after construction; a stable frame never calls it.
    pub fn init_text(&mut self) -> Result<(), RenderError> {
        if self.text.is_some() {
            return Ok(());
        }
        let resources = TextResources::new(
            &self.device,
            &self.queue,
            TARGET_FORMAT,
            self.width,
            self.height,
        )
        .map_err(|error| RenderError::DeviceRequest(error.to_string()))?;
        self.text = Some(resources);
        Ok(())
    }

    /// Create the glyphon resources for the depth route's resolve target.
    ///
    /// The depth target is `Rgba8Unorm`, so it needs its own atlas: glyphon
    /// builds one pipeline per target format. Idempotent, like
    /// [`Self::init_text`].
    ///
    /// # Errors
    ///
    /// [`RenderError::DeviceRequest`] when the atlas cannot be created.
    #[cfg(feature = "experimental-depth")]
    pub fn init_depth_text(&mut self) -> Result<(), RenderError> {
        if self.depth_text.is_some() {
            return Ok(());
        }
        let resources = TextResources::new(
            &self.device,
            &self.queue,
            crate::render::backends::offscreen::depth::DEPTH_COLOR_FORMAT,
            self.width,
            self.height,
        )
        .map_err(|error| RenderError::DeviceRequest(error.to_string()))?;
        self.depth_text = Some(resources);
        Ok(())
    }

    /// Whether the text resources exist.
    pub fn has_text(&self) -> bool {
        self.text.is_some()
    }

    /// Whether the depth-target text resources exist.
    #[cfg(feature = "experimental-depth")]
    pub fn has_depth_text(&self) -> bool {
        self.depth_text.is_some()
    }

    /// Work reported by the most recent text overlay.
    pub fn last_text_stats(&self) -> Option<TextRenderStats> {
        self.last_text_stats
    }

    /// Prepare a text overlay without encoding it.
    ///
    /// Preparation runs glyphon's `prepare`, which rasterizes any glyph that
    /// is not yet in the atlas and writes the vertex buffer. It is the only
    /// text stage that can shape, and only through
    /// [`TextService::glyphon_buffer`], once per distinct `(text, style)` pair
    /// the specs carry.
    ///
    /// # Errors
    ///
    /// Returns [`RenderError::DeviceRequest`] when the text resources are
    /// missing or glyphon rejects the areas.
    pub fn prepare_text(
        &mut self,
        service: &mut TextService,
        specs: &[TextAreaSpec],
    ) -> Result<TextOverlay, RenderError> {
        let Some(resources) = self.text.as_mut() else {
            return Err(RenderError::DeviceRequest(
                "text resources are not initialized".to_string(),
            ));
        };
        TextOverlay::prepare(resources, service, specs, &self.device, &self.queue)
            .map_err(|error| RenderError::DeviceRequest(error.to_string()))
    }

    /// Prepare a text overlay for the depth route's resolve target.
    ///
    /// Same work as [`Self::prepare_text`], against the depth-target atlas.
    /// Call [`Self::init_depth_text`] once before the first call.
    ///
    /// # Errors
    ///
    /// [`RenderError::DeviceRequest`] when the depth text resources are missing
    /// or glyphon rejects the areas.
    #[cfg(feature = "experimental-depth")]
    pub fn prepare_depth_text(
        &mut self,
        service: &mut TextService,
        specs: &[TextAreaSpec],
    ) -> Result<TextOverlay, RenderError> {
        let Some(resources) = self.depth_text.as_mut() else {
            return Err(RenderError::DeviceRequest(
                "depth text resources are not initialized".to_string(),
            ));
        };
        TextOverlay::prepare(resources, service, specs, &self.device, &self.queue)
            .map_err(|error| RenderError::DeviceRequest(error.to_string()))
    }

    /// Encode a prepared overlay into the resolved target and submit.
    ///
    /// The pass loads the existing color, so the curve image underneath is
    /// preserved. Text is drawn after the curves and after MSAA resolve. This
    /// is the convenience entry; a frame coordinator uses
    /// [`Self::encode_text_overlay_into`] and submits once itself.
    ///
    /// # Errors
    ///
    /// Returns [`RenderError::DeviceRequest`] when the text resources are
    /// missing or glyphon rejects the pass.
    pub fn draw_text_overlay(&mut self, overlay: &mut TextOverlay) -> Result<(), RenderError> {
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("GX text overlay encoder"),
            });
        self.encode_text_overlay_into(overlay, &mut encoder)?;
        let submission = self.queue.submit([encoder.finish()]);
        self.last_draw_submission = Some(submission);
        Ok(())
    }

    /// Encode a prepared overlay into the caller's encoder, without submitting.
    ///
    /// The overlay draws into the ordinary sRGB resolve. Submission ownership
    /// stays with the caller, so the stroke pass and the text pass can share
    /// one command buffer.
    ///
    /// # Errors
    ///
    /// [`RenderError::DeviceRequest`] when the text resources are missing or
    /// glyphon rejects the pass.
    pub fn encode_text_overlay_into(
        &mut self,
        overlay: &mut TextOverlay,
        encoder: &mut wgpu::CommandEncoder,
    ) -> Result<(), RenderError> {
        let Some(resources) = self.text.as_ref() else {
            return Err(RenderError::DeviceRequest(
                "text resources are not initialized".to_string(),
            ));
        };
        overlay
            .encode_into(resources, encoder, &self.resolved_view)
            .map_err(|error| RenderError::DeviceRequest(error.to_string()))?;
        self.last_text_stats = Some(overlay.stats());
        Ok(())
    }

    /// Borrow the device for a caller that owns the frame's encoder.
    ///
    /// A frame coordinator that encodes the stroke pass and the text pass into
    /// one command buffer needs the same device the renderer created. This
    /// accessor exists so the coordinator never has to reach into the struct.
    pub fn device(&self) -> &wgpu::Device {
        &self.device
    }

    /// Borrow the queue, for a caller that submits its own frame encoder.
    ///
    /// The resident text overlay registers its completion callback on this
    /// queue after the caller's submit, so the coordinator needs the same queue
    /// the renderer uses.
    pub fn queue(&self) -> &wgpu::Queue {
        &self.queue
    }

    /// Submit one finished frame encoder and record it as the latest draw.
    ///
    /// This is the coordinator's single submit for a frame that encoded text
    /// into the final colour target. A caller that also encoded a depth plan
    /// must confirm that plan through the depth entry that owns it; this method
    /// only records the submission index so
    /// [`Self::wait_for_last_draw`] covers the text pass too.
    ///
    /// # Errors
    ///
    /// [`RenderError::DeviceRequest`] when the command buffer cannot be
    /// finished or submitted.
    pub fn submit(&mut self, encoder: wgpu::CommandEncoder) -> Result<(), RenderError> {
        let submission = self.queue.submit([encoder.finish()]);
        self.last_draw_submission = Some(submission);
        // The encoder really reached the queue, so a prepared resident frame may
        // publish. Without this confirmation `finish_resident_text` treats the
        // frame as dropped and restages it.
        if let Some(resident) = self.resident_text.as_mut() {
            resident.note_submitted();
        }
        Ok(())
    }

    /// Encode a prepared overlay into the depth route's resolve, without
    /// submitting.
    ///
    /// This is the entry that puts text on the same final colour result the
    /// strokes resolved into. A readback or a present of that target therefore
    /// contains the text, and the frame keeps one submission.
    ///
    /// The gate is the frame's encoded state, not its report: a coordinator
    /// encodes the depth pass, then the text pass, then submits once, so at
    /// this point the report does not exist yet. A frame that was never
    /// encoded, or whose encode was aborted, has no encoded state and is
    /// rejected.
    ///
    /// # Errors
    ///
    /// [`RenderError::NoDepthFrame`] when the current attachments hold no
    /// encoded depth frame, and [`RenderError::DeviceRequest`] when the depth
    /// text resources are missing or glyphon rejects the pass.
    #[cfg(feature = "experimental-depth")]
    pub fn encode_text_overlay_into_depth(
        &mut self,
        overlay: &mut TextOverlay,
        encoder: &mut wgpu::CommandEncoder,
    ) -> Result<(), RenderError> {
        if !self.depth_frame_encoded {
            return Err(RenderError::NoDepthFrame);
        }
        let Some(route) = self.depth.as_ref() else {
            return Err(RenderError::NoDepthFrame);
        };
        let Some(resources) = self.depth_text.as_ref() else {
            return Err(RenderError::DeviceRequest(
                "depth text resources are not initialized".to_string(),
            ));
        };
        overlay
            .encode_into(resources, encoder, route.resolved_view())
            .map_err(|error| RenderError::DeviceRequest(error.to_string()))?;
        self.last_text_stats = Some(overlay.stats());
        Ok(())
    }
}
