//! Text resource ownership for the ordered window coordinator.
use crate::render::primitives::text::{TextBatchRequest, TextBatchTransaction, TextResources};
use crate::render::{RenderError, SurfaceRenderer};
use crate::text::TextService;

impl SurfaceRenderer<'_> {
    /// Prepare text against the ordered resolve format, retaining the atlas.
    pub fn prepare_depth_text_batch(
        &mut self,
        service: &mut TextService,
        request: TextBatchRequest,
    ) -> Result<TextBatchTransaction, RenderError> {
        if self.depth_text.is_none() {
            self.depth_text = Some(TextResources::new(
                &self.device,
                &self.queue,
                crate::render::DEPTH_COLOR_FORMAT,
                self.config.width,
                self.config.height,
            )?);
        }
        let resources = self
            .depth_text
            .as_mut()
            .ok_or(crate::render::primitives::text::TextRenderError::NotInitialized)?;
        let mut transaction = TextBatchTransaction::new(request);
        transaction.prepare(resources, service, &self.device, &self.queue)?;
        Ok(transaction)
    }
}
