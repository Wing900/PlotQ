//! Resident eligibility and pre-submit fallback for ordered resolve targets.
use super::resident_overlay;
use crate::render::RenderError;
use crate::render::primitives::text::resident::{
    AtlasError, EncodeError, FlushBlock, FlushOutcome, OverlayError, OverlayLabel, ResidentText,
};
use crate::render::primitives::text::rotation::{QuarterTurn, quarter_turn};
use crate::render::primitives::text::{TextBatchRequest, TextRenderError, clip_to_bounds};
use crate::text::TextService;

fn prepare(
    slot: &mut Option<ResidentText>,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    target_size: (u32, u32),
    request: &TextBatchRequest,
    service: &mut TextService,
) -> Result<bool, RenderError> {
    const CAPACITY: u32 = 8192;
    if (request.target_width_px, request.target_height_px) != target_size {
        return Ok(false);
    }
    let height = f64::from(request.target_height_px);
    let mut labels = Vec::with_capacity(request.labels.len().min(CAPACITY as usize));
    for label in request.drawable_labels() {
        let left = f64::from(label.placement.left);
        let top = f64::from(label.placement.top);
        if !left.is_finite() || !top.is_finite() {
            return Err(
                TextRenderError::Prepare("non-finite ordered text placement".into()).into(),
            );
        }
        if left < 0.0
            || left > f64::from(request.target_width_px)
            || label.id.slot >= CAPACITY
            || label.clip.is_some_and(|c| {
                let b = clip_to_bounds(c, request.target_height_px);
                c.left_px != f64::from(b.left)
                    || c.left_px + c.width_px != f64::from(b.right)
                    || height - c.top_px != f64::from(b.top)
                    || height - c.top_px + c.height_px != f64::from(b.bottom)
            })
        {
            return Ok(false);
        }
        let turn = if label.rotation_degrees == 0.0 {
            0
        } else {
            match quarter_turn(label.rotation_degrees) {
                Some(QuarterTurn::One) => 1,
                Some(QuarterTurn::Two) => 2,
                Some(QuarterTurn::Three) => 3,
                None => return Ok(false),
            }
        };
        labels.push(OverlayLabel {
            id: label.id,
            shaped: label.shaped.clone(),
            pen_x: left,
            baseline_y: height - top - label.shaped.metrics.ascent_px,
            color: label.color,
            clip: label.clip,
            painter_rank: labels.len() as u32,
            rotation: crate::text::TextRotation::Quarter(turn),
        });
    }
    if labels.is_empty() {
        return Ok(false);
    }
    if slot.is_none() {
        *slot = Some(
            ResidentText::new(
                device,
                crate::render::DEPTH_COLOR_FORMAT,
                request.target_width_px,
                request.target_height_px,
                CAPACITY,
                512,
                2048,
                16,
            )
            .map_err(|error| RenderError::DeviceRequest(error.to_string()))?,
        );
    }
    let overlay = slot.as_mut().ok_or(TextRenderError::NotInitialized)?;
    if !overlay.has_submission_room() {
        return Ok(false);
    }
    overlay.set_target_size(request.target_width_px, request.target_height_px);
    match overlay.prepare(device, queue, service, &labels) {
        Ok(_) => Ok(true),
        Err(error) => match error {
            OverlayError::Atlas(
                AtlasError::AllPinned { .. }
                | AtlasError::GlyphTooLarge { .. }
                | AtlasError::TooManyInFlight { .. },
            )
            | OverlayError::Encode(EncodeError::ArenaFull { .. }) => Ok(false),
            _ => Err(RenderError::DeviceRequest(error.to_string())),
        },
    }
}

pub(super) fn encode(
    slot: &mut Option<ResidentText>,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    view: &wgpu::TextureView,
    encoder: &mut wgpu::CommandEncoder,
    size: (u32, u32),
    request: &TextBatchRequest,
    service: &mut TextService,
) -> Result<bool, RenderError> {
    if !prepare(slot, device, queue, size, request, service)? {
        return Ok(false);
    }
    let overlay = slot.as_mut().ok_or(TextRenderError::NotInitialized)?;
    let flush = resident_overlay::encode(overlay, device, queue, view, encoder, true);
    if flush.is_encoded() {
        return Ok(true);
    }
    overlay.abort_uploads();
    if matches!(flush, FlushOutcome::Parked(FlushBlock::NoSlot { .. })) {
        return Ok(false);
    }
    Err(RenderError::DeviceRequest(format!(
        "ordered resident upload failed: {flush:?}"
    )))
}
