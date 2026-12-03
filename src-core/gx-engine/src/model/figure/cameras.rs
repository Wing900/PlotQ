//! Figure-owned camera inputs shared by immutable frame snapshots.
use super::{
    Domain, Domains, FigureInputError, FigureInputs, FigureSnapshot, InputUpdate, ViewId,
    declarations::Declaration,
};
use crate::{
    model::{Revision, composition::ViewKind},
    solve::camera3d::{Camera3dRequest, Projection3d},
};

/// Raw camera intent and the standard stored aspect used by public view-basis queries.
#[derive(Clone, Copy, Debug)]
pub struct CameraInput {
    /// Inputs consumed by the device-independent camera solver.
    pub request: Camera3dRequest,
    /// Exact normalized aspect before camera basis normalization.
    pub stored_box_aspect: [f64; 3],
}

impl CameraInput {
    /// Compare exact declaration bits, retaining signed-zero and NaN payloads.
    /// This is input identity, not approximate numerical-result equivalence.
    pub fn same_input(&self, other: &Self) -> bool {
        fn scalars(input: &CameraInput) -> impl Iterator<Item = f64> + '_ {
            let r = &input.request;
            r.limits
                .into_iter()
                .flatten()
                .chain(r.box_aspect)
                .chain([r.zoom, r.elev_deg, r.azim_deg, r.roll_deg, r.distance])
                .chain(input.stored_box_aspect)
        }
        let projection = match (self.request.projection, other.request.projection) {
            (Projection3d::Orthographic, Projection3d::Orthographic) => true,
            (
                Projection3d::Perspective { focal_length: a },
                Projection3d::Perspective { focal_length: b },
            ) => a.to_bits() == b.to_bits(),
            _ => false,
        };
        projection
            && scalars(self)
                .zip(scalars(other))
                .all(|(a, b)| a.to_bits() == b.to_bits())
    }
}

impl FigureInputs<Declaration> {
    /// Atomically receive camera intents. Unchanged inputs keep their domain stamp.
    /// Numerical validity is checked by the solver; invalid pending input does not
    /// replace an accepted frame. No geometry payload is copied by this operation.
    pub fn update_cameras(
        &mut self,
        expected: Revision,
        declarations: Vec<(ViewId, CameraInput)>,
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
        for (id, camera) in declarations {
            if !seen.insert(id) {
                return Err(FigureInputError::DuplicateUpdate);
            }
            let Declaration::View(view) = self.input(id)? else {
                return Err(FigureInputError::Identity(id));
            };
            if view.kind != ViewKind::Scene3d {
                return Err(FigureInputError::Identity(id));
            }
            if view
                .camera
                .as_ref()
                .is_some_and(|old| old.same_input(&camera))
            {
                continue;
            }
            let mut view = view.clone();
            view.camera = Some(camera);
            updates.push(InputUpdate {
                id,
                changes: Domains::one(Domain::Camera),
                input: Declaration::View(view),
            });
        }
        self.update_batch(expected, updates)
    }
}

impl FigureSnapshot<Declaration> {
    /// Retrieve the exact owned camera used by this solve transaction.
    pub fn camera_input(&self, id: ViewId) -> Result<CameraInput, FigureInputError> {
        match self.get(id).map(|entry| entry.input()) {
            Some(Declaration::View(view)) if view.kind == ViewKind::Scene3d => {
                view.camera.ok_or(FigureInputError::Identity(id))
            }
            _ => Err(FigureInputError::Identity(id)),
        }
    }
}
