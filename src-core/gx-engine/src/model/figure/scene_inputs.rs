//! Atomic receiver for partial 3D camera, layout and primitive declarations.
use super::{
    Domain, Domains, FigureInputError, FigureInputs, InputUpdate, ViewId, cameras::CameraInput,
    declarations::Declaration,
};
use crate::model::{Revision, composition::ViewKind};
use std::sync::Arc;

/// Atomic partial replacement of a 3D view's owned declarations.
pub struct SceneInputUpdate {
    /// Exact view generation.
    pub id: ViewId,
    /// Camera intent, or None to retain the current camera.
    pub camera: Option<CameraInput>,
    /// Layout intent, or None to retain the current layout.
    pub layout: Option<Arc<super::scene_layout::SceneLayoutInput>>,
    /// Complete active order and primitive changes, or None to retain geometry.
    pub geometry: Option<super::scene_geometry::SceneGeometryUpdate>,
}

impl FigureInputs<Declaration> {
    /// Publish scene input changes at one input revision, preserving the
    /// independent invalidation stamps of every unaffected view/domain.
    pub fn update_scene_inputs(
        &mut self,
        expected: Revision,
        declarations: impl ExactSizeIterator<Item = SceneInputUpdate>,
    ) -> Result<Revision, FigureInputError> {
        self.ensure_open()?;
        if self.revision() != expected {
            return Err(FigureInputError::Conflict);
        }
        let mut seen = std::collections::HashSet::new();
        seen.try_reserve(declarations.len())
            .map_err(|_| FigureInputError::Allocation)?;
        let mut updates = Vec::new();
        updates
            .try_reserve(declarations.len())
            .map_err(|_| FigureInputError::Allocation)?;
        for SceneInputUpdate {
            id,
            camera,
            layout,
            geometry,
        } in declarations
        {
            if !seen.insert(id) {
                return Err(FigureInputError::DuplicateUpdate);
            }
            let Declaration::View(view) = self.input(id)? else {
                return Err(FigureInputError::Identity(id));
            };
            if view.kind != ViewKind::Scene3d {
                return Err(FigureInputError::Identity(id));
            }
            let mut view = view.clone();
            let mut changes = Domains::NONE;
            if let Some(camera) = camera
                && !view
                    .camera
                    .as_ref()
                    .is_some_and(|old| old.same_input(&camera))
            {
                view.camera = Some(Arc::new(camera));
                changes = changes.union(Domains::one(Domain::Camera));
            }
            if let Some(layout) = layout {
                let changed = view.scene_layout.as_ref().map_or(
                    Domains::one(Domain::Layout)
                        .union(Domains::one(Domain::Style))
                        .union(Domains::one(Domain::Font)),
                    |old| layout.changes_from(old),
                );
                if changed != Domains::NONE {
                    view.scene_layout = Some(layout);
                }
                changes = changes.union(changed);
            }
            if let Some(geometry) = geometry {
                let (geometry, changed) = super::scene_geometry::SceneGeometryInput::receive(
                    view.scene_geometry.as_ref(),
                    geometry,
                )
                .map_err(FigureInputError::SceneGeometry)?;
                view.scene_geometry = Some(geometry);
                changes = changes.union(changed);
            }
            if changes == Domains::NONE {
                continue;
            }
            updates.push(InputUpdate {
                id,
                changes,
                input: Declaration::View(view),
            });
        }
        self.update_batch(expected, updates)
    }
}
