//! Identity, coverage and clip validation before Figure GPU preparation.
use crate::draw::clip::{ClipRequest, ClipTarget, ScissorAction, ScissorRect, resolve_clip};
use crate::render::RenderError;
use crate::render::chart::figure::{FigureFill, FigureFills, FigureFrame, FigurePrimitive};
use std::collections::HashSet;

pub(super) struct PreparedFill {
    pub request: FigureFill,
    pub clip: ScissorAction,
    /// Contiguous Figure fills sharing this effective clip; zero on followers.
    pub run: usize,
}

pub(super) fn preflight(
    frame: &FigureFrame<'_>,
    fills: Option<&FigureFills<'_>>,
    actions: &[ScissorAction],
    size: [u32; 2],
) -> Result<Vec<PreparedFill>, RenderError> {
    let error = |text: &str| RenderError::Figure(text.to_owned());
    let target = ClipTarget::new(size[0], size[1]).map_err(|e| error(&e.to_string()))?;
    let mut used = vec![false; fills.map_or(0, |source| source.requests.len())];
    let mut handles = HashSet::new();
    let mut result: Vec<PreparedFill> = Vec::new();
    let mut run_start: Option<usize> = None;
    for (item, action) in frame.items.iter().zip(actions) {
        let FigurePrimitive::Fill(index) = item.primitive else {
            run_start = None;
            continue;
        };
        let source = fills.ok_or_else(|| error("fill item requires FigureFills authority"))?;
        let request = source
            .requests
            .get(index as usize)
            .ok_or_else(|| error("unknown fill index"))?;
        if used[index as usize] || !handles.insert(request.handle) {
            return Err(error(
                "each fill request and handle must occur exactly once",
            ));
        }
        used[index as usize] = true;
        source
            .scene
            .style(request.handle)
            .map_err(|e| error(&e.to_string()))?;
        let clip = resolve_clip(
            target,
            &[0],
            &[ClipRequest {
                slot: 0,
                rect: source
                    .scene
                    .style(request.handle)
                    .map_err(|e| error(&e.to_string()))?
                    .clip,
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
        let continuation = run_start.filter(|&start| result[start].clip == intersection);
        if let Some(start) = continuation {
            result[start].run += 1;
        } else {
            run_start = Some(result.len());
        }
        result.push(PreparedFill {
            request: *request,
            clip: intersection,
            run: usize::from(continuation.is_none()),
        });
    }
    if used.iter().any(|used| !used) {
        return Err(error("unreferenced fill request"));
    }
    Ok(result)
}
