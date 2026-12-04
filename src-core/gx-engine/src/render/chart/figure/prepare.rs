//! Validate all typed references and scissors before opening any GPU transaction.
use super::{FigureFrame, FigurePrimitive};
use crate::draw::{
    clip::{ClipRequest, ClipTarget, ScissorAction, resolve_clip},
    frame::{FrameSlot, FrameTarget},
};
use crate::render::RenderError;
use std::collections::HashSet;

pub(crate) struct PreparedFigure {
    pub slots: Vec<FrameSlot>,
    pub actions: Vec<ScissorAction>,
    pub rect_bytes: Vec<u8>,
    pub rect_visible: Vec<bool>,
}
impl FigureFrame<'_> {
    pub(crate) fn prepare(
        &self,
        width: u32,
        height: u32,
        path_count: usize,
    ) -> Result<PreparedFigure, RenderError> {
        let error = |message: &str| RenderError::Figure(message.to_owned());
        let target = ClipTarget::new(width, height).map_err(|e| error(&e.to_string()))?;
        let mut labels = HashSet::with_capacity(self.labels.len());
        for label in self.labels {
            if !labels.insert(label.id) {
                return Err(error("duplicate full text label id"));
            }
        }
        let mut used = vec![false; self.strokes.len()];
        let mut used_paths = vec![false; path_count];
        let mut slots = Vec::with_capacity(self.strokes.len());
        let mut requests = Vec::with_capacity(self.items.len());
        let mut order = Vec::with_capacity(self.items.len());
        let mut rect_bytes = Vec::new();
        let mut rect_visible = Vec::new();
        for (index, item) in self.items.iter().enumerate() {
            let slot = u32::try_from(index).map_err(|_| error("figure item count exceeds u32"))?;
            order.push(slot);
            requests.push(ClipRequest {
                slot,
                rect: item.clip,
            });
            match item.primitive {
                FigurePrimitive::Rect(rect) => {
                    let (bytes, visible) = rect
                        .pack([width, height])
                        .map_err(|e| error(&e.to_string()))?;
                    rect_bytes.extend_from_slice(&bytes);
                    rect_visible.push(visible);
                }
                FigurePrimitive::Stroke(stroke) | FigurePrimitive::Path(stroke) => {
                    let is_path = matches!(item.primitive, FigurePrimitive::Path(_));
                    let visited = if is_path { &mut used_paths } else { &mut used }
                        .get_mut(stroke as usize)
                        .ok_or_else(|| error("unknown stroke index"))?;
                    if *visited {
                        return Err(error("a stroke request must occur exactly once"));
                    }
                    *visited = true;
                    slots.push(FrameSlot {
                        slot: slots.len() as u32,
                        target: if is_path {
                            FrameTarget::Path(stroke)
                        } else {
                            FrameTarget::Line(stroke)
                        },
                        zorder: 0.,
                        insertion_index: u64::from(slot),
                        clip: item.clip,
                    });
                }
                #[cfg(feature = "gpu-marker")]
                FigurePrimitive::Marker(_) => {
                    // The additive marker authority validates this index and
                    // full collection identity before any GPU preparation.
                }
                #[cfg(feature = "gpu-image")]
                FigurePrimitive::Image(_) => {
                    // Separate image authority preflight validates the full identity.
                }
                #[cfg(feature = "gpu-fill")]
                FigurePrimitive::Fill(_) => {}
                #[cfg(feature = "experimental-depth")]
                FigurePrimitive::Scene3d(_) => {}
                FigurePrimitive::Text(id) => {
                    if !labels.contains(&id) {
                        return Err(error("unknown or stale text label id"));
                    }
                }
            }
        }
        if used.iter().chain(&used_paths).any(|used| !used) {
            return Err(error("unreferenced stroke request"));
        }
        let clips = resolve_clip(target, &order, &requests).map_err(|e| error(&e.to_string()))?;
        let actions = (0..self.items.len())
            .map(|i| clips.action(i, target).map_err(|e| error(&e.to_string())))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(PreparedFigure {
            slots,
            actions,
            rect_bytes,
            rect_visible,
        })
    }
}
