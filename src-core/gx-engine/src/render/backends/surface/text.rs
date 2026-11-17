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

    /// Size of the resident text target, or `None` before the first prepare.
    ///
    /// A window resize must leave this equal to the window's physical size;
    /// otherwise the next overlay is prepared against a stale viewport.
    pub fn text_target_size(&self) -> Option<(u32, u32)> {
        self.depth_text
            .as_ref()
            .map(|resources| (resources.width(), resources.height()))
    }

    /// The window's physical size, in pixels.
    ///
    /// The text target follows this value; the two are equal on every frame
    /// that is not suspended.
    pub fn window_size(&self) -> (u32, u32) {
        (self.config.width, self.config.height)
    }

    /// Number of overlay draws the window path has skipped so far.
    ///
    /// A skipped frame encodes nothing, so its counters stay absent; this
    /// counter is the only cumulative record of them.
    pub fn skipped_frames(&self) -> u64 {
        self.skipped_frames
    }
}
