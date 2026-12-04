//! Compatibility Figure entries; frame ownership lives in composition.
#[cfg(feature = "gpu-marker")]
use crate::render::chart::figure::FigureMarkers;
use crate::render::chart::figure::{FigureFrame, FigureFrameReceipt, FigureResources};
use crate::render::{OffscreenRenderer, RenderError};
use crate::text::TextService;

impl OffscreenRenderer {
    /// Prepare every item, then interleave strokes and resident labels in one pass.
    ///
    /// Explicit painter order and independent stroke transforms are retained.
    /// No wait/readback occurs. A refusal before submit leaves previous pixels
    /// intact; staged text/stroke uploads are aborted through their native owners.
    /// An initialized resident overlay is required when labels are supplied.
    /// Resident polygon fills require explicit FigureFills authority.
    pub fn draw_figure(
        &mut self,
        frame: FigureFrame<'_>,
        service: &mut TextService,
    ) -> Result<FigureFrameReceipt, RenderError> {
        self.draw_figure_with_resources(frame, service, FigureResources::default())
    }

    /// Draw resident collections interleaved with every other Figure primitive.
    /// Collection views are independent; upload/submit ownership is shared.
    #[cfg(feature = "gpu-marker")]
    pub fn draw_figure_with_markers(
        &mut self,
        frame: FigureFrame<'_>,
        service: &mut TextService,
        markers: FigureMarkers<'_>,
    ) -> Result<FigureFrameReceipt, RenderError> {
        self.draw_figure_with_resources(
            frame,
            service,
            FigureResources {
                markers: Some(markers),
                ..Default::default()
            },
        )
    }

    /// Draw all borrowed native authorities in one ordered Figure transaction.
    /// Image and marker views are independent; uploads, pass and submit are shared.
    pub fn draw_figure_with_resources(
        &mut self,
        frame: FigureFrame<'_>,
        service: &mut TextService,
        resources: FigureResources<'_>,
    ) -> Result<FigureFrameReceipt, RenderError> {
        self.draw_composition_frame(
            frame,
            service,
            crate::render::backends::composition::CompositionResources {
                figure: resources,
                ..Default::default()
            },
        )
    }
}
