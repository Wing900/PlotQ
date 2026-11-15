//! Exact request-order identity cache; generations protect removal and slot reuse.
use super::super::{LineRenderRequest, resources::LineResources};
use super::store::{DenseLineStore, LineSlotRef};
use crate::model::LineId;

#[derive(Default)]
pub(super) struct RequestIdentities {
    entries: Vec<(LineId, Option<LineSlotRef>)>,
}

impl RequestIdentities {
    pub(super) fn resolve_into(
        &mut self,
        requests: &[LineRenderRequest<'_>],
        store: &mut DenseLineStore,
        layout: &wgpu::BindGroupLayout,
        arena: bool,
        out: &mut Vec<Option<LineSlotRef>>,
    ) {
        out.clear();
        out.reserve(requests.len());
        self.entries.truncate(requests.len());
        for (index, request) in requests.iter().enumerate() {
            let id = request.line.id();
            let cached = self
                .entries
                .get(index)
                .filter(|entry| entry.0 == id)
                .and_then(|entry| entry.1)
                .filter(|reference| store.get(*reference).is_some());
            let style = request.line.style();
            let reference = if style.visible && style.width_points != 0.0 {
                Some(cached.unwrap_or_else(|| {
                    store.resolve_or_insert(id, || LineResources::new(layout, arena))
                }))
            } else {
                cached
            };
            if index < self.entries.len() {
                self.entries[index] = (id, reference);
            } else {
                self.entries.push((id, reference));
            }
            out.push(if style.visible && style.width_points != 0.0 {
                reference
            } else {
                None
            });
        }
    }
}
