//! Single-scene compatibility entry into the shared Figure coordinator.
use super::{Scene3d, Scene3dFrame, Scene3dReceipt, Scene3dView};
use crate::render::backends::{FigureSurface, composition::CompositionResources};
use crate::render::chart::figure::{FigureFrame, FigureItem, FigurePrimitive};
use crate::render::{OffscreenRenderer, RenderError};
use crate::text::TextService;

impl OffscreenRenderer {
    /// Delegate one standard 3D scene to the same Figure transaction as 2D and
    /// heterogeneous views. Text is prepared once by that transaction.
    pub fn draw_managed_scene3d<'a>(
        &mut self,
        scene: &'a mut Scene3d,
        mut frame: Scene3dFrame<'a>,
        service: &mut TextService,
        surface: Option<&mut FigureSurface>,
    ) -> Result<Option<Scene3dReceipt>, RenderError> {
        let labels = frame.labels;
        frame.labels = &[];
        let mut items = Vec::with_capacity(labels.len() + 1);
        items.push(FigureItem {
            primitive: FigurePrimitive::Scene3d(0),
            clip: None,
        });
        items.extend(labels.iter().map(|label| FigureItem {
            primitive: FigurePrimitive::Text(label.id),
            clip: None,
        }));
        let frame_input = FigureFrame {
            strokes: &[],
            labels,
            items: &items,
        };
        let resources = CompositionResources {
            scenes3d: vec![Scene3dView { scene, frame }],
            ..Default::default()
        };
        let result = if let Some(surface) = surface {
            self.draw_composition_on_surface(surface, frame_input, service, resources)?
        } else {
            Some(self.draw_composition_frame(frame_input, service, resources)?)
        };
        // The single participant passed preflight and yields exactly one receipt.
        Ok(result.map(|mut receipt| receipt.scenes3d.swap_remove(0)))
    }
}
