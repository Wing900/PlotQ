//! Marker authority preflight, before any Figure GPU owner starts a frame.
use crate::render::RenderError;
use crate::render::chart::figure::{FigureFrame, FigureMarkers, FigurePrimitive};
use crate::render::primitives::marker::{MarkerDraw, resources::MarkerFrameRequest};
use std::collections::HashSet;

pub(super) fn preflight(
    frame: &FigureFrame<'_>,
    markers: Option<&FigureMarkers<'_>>,
) -> Result<Vec<MarkerFrameRequest>, RenderError> {
    let error = |text: &str| RenderError::Figure(text.to_owned());
    let mut used = vec![false; markers.map_or(0, |source| source.requests.len())];
    let mut handles = HashSet::new();
    let mut prepared = Vec::new();
    for item in frame.items {
        let FigurePrimitive::Marker(index) = item.primitive else {
            continue;
        };
        let source =
            markers.ok_or_else(|| error("marker item requires FigureMarkers authority"))?;
        let request = source
            .requests
            .get(index as usize)
            .ok_or_else(|| error("unknown marker index"))?;
        let visited = &mut used[index as usize];
        if *visited || !handles.insert(request.handle) {
            return Err(error(
                "each marker request and handle must occur exactly once",
            ));
        }
        *visited = true;
        source
            .scene
            .points(request.handle)
            .map_err(|e| error(&e.to_string()))?;
        prepared.push(MarkerFrameRequest {
            handle: request.handle,
            transform: request.transform,
            draw: MarkerDraw { clip: item.clip },
            depth: 0.0,
        });
    }
    if used.iter().any(|used| !used) {
        return Err(error("unreferenced marker request"));
    }
    Ok(prepared)
}
