//! One Figure preparation, ordered encoding, upload and submit owner.
//! Existing 2D and single-3D entries delegate here.
pub(crate) mod backdrop;
#[cfg(feature = "experimental-depth")]
mod diagnostics;
mod encode;
pub(crate) mod retained;
mod transaction;
#[cfg(feature = "experimental-depth")]
pub use diagnostics::CompositionTiming;
#[cfg(feature = "experimental-depth")]
pub(crate) mod figure_alpha;
#[cfg(feature = "gpu-fill")]
mod figure_fills;
#[cfg(feature = "gpu-image")]
mod figure_images;
#[cfg(feature = "gpu-marker")]
mod figure_markers;

use crate::render::chart::figure::{FigureFrame, FigureFrameReceipt, FigureResources};
use crate::render::{OffscreenRenderer, RenderError};
use crate::text::TextService;

/// Native authorities for one Figure. Payloads remain owned by their subsystem;
/// scene participants borrow distinct retained view instances, never a window.
#[derive(Default)]
pub struct CompositionResources<'a> {
    /// Existing native line/marker/fill/image resources and global text list.
    pub figure: FigureResources<'a>,
    /// Native view instances, referenced by ordered Scene3d item indices.
    #[cfg(feature = "experimental-depth")]
    pub scenes3d: Vec<super::scene3d::Scene3dView<'a>>,
}

/// Deterministic refusal for the dedicated native performance/rollback probe.
/// Absent from normal product builds.
#[cfg(all(feature = "test-hooks", feature = "experimental-depth"))]
#[derive(Clone, Copy, Debug)]
pub enum CompositionFailure {
    /// Drop the encoder after this native view has encoded both graphics passes.
    AfterView(u32),
    /// Refuse the next shared staging acquisition, exercising its Parked path.
    UploadPressure,
}

impl OffscreenRenderer {
    /// Arm one refusal in a build explicitly enabling test-hooks.
    #[cfg(all(feature = "test-hooks", feature = "experimental-depth"))]
    pub fn refuse_next_composition_for_probe(&mut self, failure: CompositionFailure) {
        self.composition_failure = Some(failure);
    }
    /// Prepare and submit all native view categories in one Figure transaction.
    /// No synchronous wait or readback; no revisions publish before submit.
    pub fn draw_composition_frame(
        &mut self,
        frame: FigureFrame<'_>,
        service: &mut TextService,
        resources: CompositionResources<'_>,
    ) -> Result<FigureFrameReceipt, RenderError> {
        self.draw_composition_transaction(
            frame,
            service,
            resources,
            #[cfg(feature = "experimental-depth")]
            None,
            None,
        )
    }

    /// Surface consumer of the same frame transaction. Temporary unavailability
    /// or staging backpressure returns None, without publishing scene resources.
    #[cfg(feature = "experimental-depth")]
    pub fn draw_composition_on_surface(
        &mut self,
        surface: &mut super::FigureSurface,
        frame: FigureFrame<'_>,
        service: &mut TextService,
        resources: CompositionResources<'_>,
    ) -> Result<Option<FigureFrameReceipt>, RenderError> {
        let Some(texture) = surface.acquire(self)? else {
            return Ok(None);
        };
        let receipt = match self.draw_composition_transaction(
            frame,
            service,
            resources,
            Some((surface, &texture)),
            None,
        ) {
            Ok(receipt) => receipt,
            Err(RenderError::FrameBusy) => return Ok(None),
            Err(error) => return Err(error),
        };
        self.queue.present(texture);
        Ok(Some(receipt))
    }
}
