//! Reversible leases of Figure-owned native scenes across one bridge call.
use crate::{rendering::runtime, scene3d::ParsedScene};
use matplotlib_gx_core::render::{
    OffscreenRenderer,
    backends::scene3d::{Scene3d, Scene3dFrame, Scene3dView},
    chart::composition::ViewId,
};
use pyo3::PyResult;
use std::collections::{HashMap, HashSet};

pub(crate) struct SceneLease<'a> {
    destination: &'a mut HashMap<ViewId, Scene3d>,
    held: Vec<(ViewId, Scene3d, bool)>,
    committed: bool,
}
impl<'a> SceneLease<'a> {
    pub fn new(
        destination: &'a mut HashMap<ViewId, Scene3d>,
        ids: &[ViewId],
        renderer: &OffscreenRenderer,
    ) -> PyResult<Self> {
        let unique: HashSet<_> = ids.iter().copied().collect();
        if unique.len() != ids.len() {
            return Err(runtime("duplicate native scene lease"));
        }
        let mut pending = HashMap::new();
        for &id in ids {
            if !destination.contains_key(&id) {
                pending.insert(id, Scene3d::new(renderer).map_err(runtime)?);
            }
        }
        let mut lease = Self {
            destination,
            held: Vec::with_capacity(ids.len()),
            committed: false,
        };
        for &id in ids {
            let (scene, existing) = if let Some(scene) = lease.destination.remove(&id) {
                (scene, true)
            } else {
                (
                    pending
                        .remove(&id)
                        .ok_or_else(|| runtime("missing staged native scene"))?,
                    false,
                )
            };
            lease.held.push((id, scene, existing));
        }
        Ok(lease)
    }
    pub fn requests<'b>(&'b mut self, payloads: &'b mut [ParsedScene]) -> Vec<Scene3dView<'b>> {
        self.held
            .iter_mut()
            .zip(payloads)
            .map(|((_, scene, _), payload)| Scene3dView {
                scene,
                frame: Scene3dFrame {
                    camera: payload.camera,
                    bounds: payload.bounds,
                    clip: payload.clip,
                    changes: std::mem::take(&mut payload.changes),
                    active: &payload.active,
                    labels: &[],
                },
            })
            .collect()
    }
    pub fn commit(&mut self) {
        self.committed = true;
    }
}
impl Drop for SceneLease<'_> {
    fn drop(&mut self) {
        for (id, scene, existing) in self.held.drain(..) {
            if existing || self.committed {
                self.destination.insert(id, scene);
            }
        }
    }
}
