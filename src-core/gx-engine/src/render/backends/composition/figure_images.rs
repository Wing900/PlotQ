//! Identity, coverage and clip validation before Figure GPU preparation.
use crate::draw::clip::{ClipRequest, ClipTarget, ScissorAction, ScissorRect, resolve_clip};
use crate::render::RenderError;
use crate::render::chart::figure::{FigureFrame, FigureImage, FigureImages, FigurePrimitive};
use std::collections::HashSet;

pub(super) struct PreparedImage {
    pub request: FigureImage,
    pub clip: ScissorAction,
}

pub(super) fn preflight(
    frame: &FigureFrame<'_>,
    images: Option<&FigureImages<'_>>,
    actions: &[ScissorAction],
    size: [u32; 2],
) -> Result<Vec<PreparedImage>, RenderError> {
    let error = |text: &str| RenderError::Figure(text.to_owned());
    let target = ClipTarget::new(size[0], size[1]).map_err(|e| error(&e.to_string()))?;
    let mut used = vec![false; images.map_or(0, |source| source.requests.len())];
    let mut handles = HashSet::new();
    let mut result = Vec::new();
    for (item, action) in frame.items.iter().zip(actions) {
        let FigurePrimitive::Image(index) = item.primitive else {
            continue;
        };
        let source = images.ok_or_else(|| error("image item requires FigureImages authority"))?;
        let request = source
            .requests
            .get(index as usize)
            .ok_or_else(|| error("unknown image index"))?;
        if used[index as usize] || !handles.insert(request.handle) {
            return Err(error(
                "each image request and handle must occur exactly once",
            ));
        }
        used[index as usize] = true;
        source
            .scene
            .dims(request.handle)
            .map_err(|e| error(&e.to_string()))?;
        let clip = resolve_clip(
            target,
            &[0],
            &[ClipRequest {
                slot: 0,
                rect: request.draw.clip,
            }],
        )
        .and_then(|plan| plan.action(0, target))
        .map_err(|e| error(&e.to_string()))?;
        let intersection = match (*action, clip) {
            (ScissorAction::Set(a), ScissorAction::Set(b)) => {
                let x = a.x().max(b.x());
                let y = a.y().max(b.y());
                let right = a.right().min(b.right());
                let bottom = a.bottom().min(b.bottom());
                if right <= x || bottom <= y {
                    ScissorAction::SkipDraw
                } else {
                    ScissorAction::Set(
                        ScissorRect::new(x, y, right - x, bottom - y)
                            .map_err(|e| error(&e.to_string()))?,
                    )
                }
            }
            _ => ScissorAction::SkipDraw,
        };
        result.push(PreparedImage {
            request: *request,
            clip: intersection,
        });
    }
    if used.iter().any(|used| !used) {
        return Err(error("unreferenced image request"));
    }
    Ok(result)
}
