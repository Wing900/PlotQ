//! Encodes the text overlay into a caller-owned render pass.
//!
//! The overlay never creates a device, a queue or a target. It borrows the
//! renderer's encoder and the resolved color view, so text and curves share
//! one submission and one target.
//!
//! # Per-label style
//!
//! Each [`TextAreaSpec`] carries its own [`StyleKey`], so one overlay can hold
//! 10 pt tick labels and a 14 pt title at the same time. A missing buffer is
//! built from that spec's own style; the overlay never applies one style to a
//! whole batch.

use crate::text::TextService;

use super::error::TextRenderError;
use super::layout::{self, TextAreaSpec};
use super::resources::TextResources;
use super::stats::TextRenderStats;

/// One prepared text overlay, ready to encode.
///
/// Bounds are per area: every spec carried its own `TextBounds` (full target
/// or the label's converted clip) into glyphon's prepare, so the overlay
/// itself needs no clip state.
pub struct TextOverlay {
    stats: TextRenderStats,
    skipped: usize,
}

impl std::fmt::Debug for TextOverlay {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TextOverlay")
            .field("areas", &self.stats.areas)
            .field("glyphs", &self.stats.glyphs)
            .field("skipped", &self.skipped)
            .finish_non_exhaustive()
    }
}

impl TextOverlay {
    /// Prepare every spec for the given target.
    ///
    /// A spec whose buffer is not resident is built through
    /// [`TextService::glyphon_buffer`] with that spec's own style, which is the
    /// only entry that shapes for glyphon. A caller that keeps the buffers
    /// across frames skips this entirely. Every spec's own bounds go straight
    /// into its glyphon area, so a per-label clip resolves inside glyphon's
    /// prepare with no extra pass.
    ///
    /// # Errors
    ///
    /// - [`TextRenderError::EmptyOverlay`] when `specs` is empty.
    /// - [`TextRenderError::OutsideTarget`] when a spec starts outside the
    ///   target horizontally.
    /// - [`TextRenderError::Prepare`] when glyphon rejects the areas.
    pub fn prepare(
        resources: &mut TextResources,
        service: &mut TextService,
        specs: &[TextAreaSpec],
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> Result<Self, TextRenderError> {
        layout::validate_specs(specs, resources.width())?;

        let before = service.shaping_calls();
        for spec in specs.iter().filter(|spec| !spec.custom_glyphs.is_empty()) {
            let key = (String::new(), spec.style);
            if !resources.has_buffer("", spec.style) {
                let buffer = service
                    .glyphon_buffer("", spec.style.to_text_style())
                    .map_err(|error| TextRenderError::Prepare(error.to_string()))?;
                resources.insert_buffer(key, buffer);
            }
        }
        for (text, style) in resources.missing_buffers(specs) {
            let buffer = service
                .glyphon_buffer(&text, style.to_text_style())
                .map_err(|error| TextRenderError::Prepare(error.to_string()))?;
            resources.insert_buffer((text, style), buffer);
        }
        let shaped_now = service.shaping_calls() - before;
        let skipped = resources.prepare_cached(device, queue, service.font_system_mut(), specs)?;

        let mut stats = TextRenderStats {
            shaping_calls: service.shaping_calls(),
            ..TextRenderStats::default()
        };
        stats.record_prepare(specs.len(), layout::total_glyphs(specs));
        stats.buffers_built = shaped_now;
        stats.distinct_buffers = resources.buffer_count();

        Ok(Self { stats, skipped })
    }

    /// Encode the prepared overlay into an open pass.
    ///
    /// The pass must target the same view and format the resources were built
    /// for, and must load rather than clear.
    ///
    /// # Errors
    ///
    /// Returns [`TextRenderError::Render`] when glyphon rejects the pass.
    pub fn encode(
        &mut self,
        resources: &TextResources,
        pass: &mut wgpu::RenderPass<'_>,
    ) -> Result<(), TextRenderError> {
        if self.stats.areas > 0 && resources.buffer_count() == 0 {
            return Err(TextRenderError::NotInitialized);
        }
        resources
            .renderer()
            .render(resources.atlas(), resources.viewport(), pass)
            .map_err(|error| TextRenderError::Render(error.to_string()))?;
        self.stats.record_render();
        Ok(())
    }

    /// Encode the prepared overlay into a pass this call opens on `target`.
    ///
    /// This is the frame-coordinator entry. It borrows the caller's encoder,
    /// opens exactly one `LoadOp::Load` pass on the supplied view and returns
    /// without submitting, so the caller keeps submission ownership and one
    /// frame reaches the queue as one command buffer.
    ///
    /// `target` must be the view the resources were built for: same size, same
    /// format, single sample. The pass loads rather than clears, so whatever
    /// the stroke route already resolved into that view stays underneath.
    ///
    /// # Errors
    ///
    /// [`TextRenderError::SizeMismatch`] when `target` does not match the
    /// resources, and [`TextRenderError::Render`] when glyphon rejects the
    /// pass.
    pub fn encode_into(
        &mut self,
        resources: &TextResources,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
    ) -> Result<(), TextRenderError> {
        self.check_target(resources, target)?;
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("PlotQ text overlay pass"),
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
        self.encode(resources, &mut pass)
    }

    /// Whether `target` is the view these resources were built for.
    ///
    /// A texture view carries no queryable size, so the check compares the
    /// view's own texture description against the resources. A mismatch means
    /// the caller prepared for one target and encodes into another, which
    /// glyphon would draw at the wrong scale instead of failing.
    fn check_target(
        &self,
        resources: &TextResources,
        target: &wgpu::TextureView,
    ) -> Result<(), TextRenderError> {
        let size = target.texture().size();
        if size.width != resources.width() || size.height != resources.height() {
            return Err(TextRenderError::SizeMismatch {
                overlay: size.width,
                target: resources.width(),
            });
        }
        Ok(())
    }

    /// Counters of this overlay.
    pub fn stats(&self) -> TextRenderStats {
        self.stats
    }

    /// Specs that had no resident buffer and were therefore not drawn.
    ///
    /// [`Self::prepare`] builds every missing buffer first, so this stays zero
    /// on that path. It exists so a caller that skips the build step can see
    /// the loss instead of silently drawing fewer labels.
    pub fn skipped(&self) -> usize {
        self.skipped
    }
}
