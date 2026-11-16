//! Text batch transaction: Prepare, Encode, Commit, Abort.
//!
//! The transaction owns a [`TextBatchRequest`] and drives it through the
//! prepare → encode → commit lifecycle:
//!
//! ```text
//! new(request)
//!   → prepare [Pending]
//!   → encode_into
//!   → commit_after_encode [Resident]
//!
//! failure at any step
//!   → abort [Aborted]
//! ```
//!
//! `TextOverlay` stays owned by the transaction until `commit_after_encode`
//! succeeds, so an encode failure never leaves a resident batch. `prepare`
//! side-effects on the shared glyphon cache/atlas are monotonic and may
//! remain after `abort`; the documentation states this explicitly.
//!
//! This module is gated behind `gpu-text` because `TextOverlay::prepare`
//! needs a `wgpu::Device` and `wgpu::Queue`.

use crate::render::primitives::text::encode::TextOverlay;
use crate::render::primitives::text::error::TextRenderError;
use crate::render::primitives::text::identity::{
    BatchState, PreparedTextBatch, TextBatchRequest, TextBatchStats,
};
use crate::render::primitives::text::layout::{total_glyphs, validate_specs};
use crate::render::primitives::text::resources::TextResources;
use crate::text::TextService;

/// One batch transaction: prepare → encode → commit or abort.
///
/// The transaction is a linear state machine:
///
/// 1. `prepare` builds missing cosmic buffers and runs glyphon prepare. The
///    batch enters [`Pending`](super::identity::BatchState::Pending) state.
/// 2. `encode_into` encodes the overlay into a caller-owned render pass. The
///    transaction records that encoding succeeded.
/// 3. `commit_after_encode` consumes the transaction and returns the batch
///    metadata in [`Resident`](super::identity::BatchState::Resident) state.
///
/// If any step fails, the caller drops the transaction via `abort`, which
/// returns metadata in [`Aborted`](super::identity::BatchState::Aborted)
/// state. Calling `commit_after_encode` without a successful `encode_into`
/// returns [`TextRenderError::NotInitialized`].
///
/// # Abort semantics
///
/// `prepare` may insert entries into the shared glyphon cache and atlas. These
/// are monotonic side-effects: they do not harm a future frame and are not
/// rolled back by `abort`. `abort` only discards the batch's logical
/// publication — it does not undo cache insertions.
pub struct TextBatchTransaction {
    request: TextBatchRequest,
    overlay: Option<TextOverlay>,
    prepared_meta: Option<PreparedTextBatch>,
    encoded: bool,
}

impl std::fmt::Debug for TextBatchTransaction {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TextBatchTransaction")
            .field("labels", &self.request.label_count())
            .field("prepared", &self.prepared_meta.is_some())
            .field("encoded", &self.encoded)
            .finish_non_exhaustive()
    }
}

impl TextBatchTransaction {
    /// Start a new transaction for the given request.
    pub fn new(request: TextBatchRequest) -> Self {
        Self {
            request,
            overlay: None,
            prepared_meta: None,
            encoded: false,
        }
    }

    /// Prepare the batch: build missing buffers and run glyphon prepare.
    ///
    /// After this call the transaction holds a [`TextOverlay`] and a
    /// [`PreparedTextBatch`] in the [`Pending`] state. The overlay has not
    /// been encoded yet.
    ///
    /// # Errors
    ///
    /// - [`TextRenderError::EmptyOverlay`] when the request has no labels.
    /// - [`TextRenderError::UnsupportedRotation`] when any label has non-zero
    ///   rotation.
    /// - [`TextRenderError::OutsideTarget`] when a label lies outside the
    ///   target.
    /// - [`TextRenderError::Prepare`] when glyphon rejects the areas.
    ///
    /// [`Pending`]: super::identity::BatchState::Pending
    pub fn prepare(
        &mut self,
        resources: &mut TextResources,
        service: &mut TextService,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> Result<(), TextRenderError> {
        if self.request.is_empty() {
            return Err(TextRenderError::EmptyOverlay);
        }
        if self.request.has_rotation() {
            let degrees = self
                .request
                .labels
                .iter()
                .find(|s| s.rotation_degrees != 0.0)
                .map(|s| s.rotation_degrees)
                .unwrap_or(0.0);
            return Err(TextRenderError::UnsupportedRotation { degrees });
        }
        if self.request.has_clip() {
            return Err(TextRenderError::UnsupportedClip);
        }

        let specs = self.request.to_area_specs();
        validate_specs(&specs, self.request.target_width_px)?;

        let shaping_before = service.shaping_calls();
        let overlay = TextOverlay::prepare(resources, service, &specs, device, queue)?;
        let shaping_after = service.shaping_calls();

        let stats = TextBatchStats {
            labels: self.request.label_count(),
            glyphs: total_glyphs(&specs),
            buffers_built: overlay.stats().buffers_built,
            distinct_buffers: overlay.stats().distinct_buffers,
            shaping_calls_delta: shaping_after - shaping_before,
            skipped: overlay.skipped(),
        };

        self.prepared_meta = Some(PreparedTextBatch {
            ids: self.request.ids(),
            state: BatchState::Pending,
            stats,
        });
        self.overlay = Some(overlay);
        self.encoded = false;
        Ok(())
    }

    /// Encode the prepared overlay into a caller-owned pass.
    ///
    /// This borrows the caller's encoder and opens one `LoadOp::Load` pass on
    /// the supplied view. After success, `commit_after_encode` may be called.
    ///
    /// # Errors
    ///
    /// - [`TextRenderError::NotInitialized`] when `prepare` was not called.
    /// - [`TextRenderError::SizeMismatch`] when the target does not match.
    /// - [`TextRenderError::Render`] when glyphon rejects the pass.
    pub fn encode_into(
        &mut self,
        resources: &TextResources,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
    ) -> Result<(), TextRenderError> {
        let overlay = self
            .overlay
            .as_mut()
            .ok_or(TextRenderError::NotInitialized)?;
        overlay.encode_into(resources, encoder, target)?;
        self.encoded = true;
        Ok(())
    }

    /// Commit the batch after a successful encode.
    ///
    /// Consumes the transaction and returns the batch metadata in the
    /// [`Resident`] state. The [`TextOverlay`] is dropped — encoding is
    /// already complete.
    ///
    /// # Errors
    ///
    /// Returns [`TextRenderError::NotInitialized`] when `encode_into` was not
    /// called or failed.
    ///
    /// [`Resident`]: super::identity::BatchState::Resident
    pub fn commit_after_encode(mut self) -> Result<PreparedTextBatch, TextRenderError> {
        if !self.encoded {
            return Err(TextRenderError::NotInitialized);
        }
        let mut meta = self
            .prepared_meta
            .take()
            .ok_or(TextRenderError::NotInitialized)?;
        self.overlay = None;
        meta.state = BatchState::Resident;
        Ok(meta)
    }

    /// Abort the transaction.
    ///
    /// Drops the [`TextOverlay`] and returns the metadata in the [`Aborted`]
    /// state. Safe to call before or after `prepare` / `encode_into`.
    ///
    /// See the type-level documentation for abort semantics regarding shared
    /// glyphon cache entries.
    ///
    /// [`Aborted`]: super::identity::BatchState::Aborted
    pub fn abort(mut self) -> PreparedTextBatch {
        self.overlay = None;
        match self.prepared_meta.take() {
            Some(mut meta) => {
                meta.state = BatchState::Aborted;
                meta
            }
            None => PreparedTextBatch {
                ids: self.request.ids(),
                state: BatchState::Aborted,
                stats: TextBatchStats::default(),
            },
        }
    }

    /// The original request.
    pub fn request(&self) -> &TextBatchRequest {
        &self.request
    }

    /// Whether `prepare` has been called successfully.
    pub fn is_prepared(&self) -> bool {
        self.prepared_meta.is_some()
    }

    /// Whether `encode_into` has been called successfully.
    pub fn is_encoded(&self) -> bool {
        self.encoded
    }

    /// Snapshot of the prepared metadata, if available.
    pub fn prepared(&self) -> Option<&PreparedTextBatch> {
        self.prepared_meta.as_ref()
    }
}
