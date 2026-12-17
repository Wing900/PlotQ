//! Retain the unchanged samples of a large opaque first stroke.
use super::backdrop::Backdrop;
use crate::model::{Line2D, LineId, LineStyle, Revision};
use crate::render::chart::figure::{FigureFrame, FigurePrimitive};
use crate::render::primitives::stroke::{LineAppearance, LineCap, LineJoin, LineView};
use crate::render::{LineFramePlan, OffscreenRenderer, RenderError};
use std::ops::Range;

#[derive(PartialEq)]
struct Key {
    id: LineId,
    count: u32,
    style: LineStyle,
    appearance: LineAppearance,
    view: LineView,
    background: [u8; 4],
}

pub(crate) struct Retained {
    key: Key,
    revision: Revision,
    // Source nodes that may change without touching the retained samples.
    edit: Range<u32>,
    pub(super) layer: Option<Backdrop>,
    pub(super) build: bool,
}

impl Retained {
    pub(super) fn next(
        previous: Option<Self>,
        renderer: &OffscreenRenderer,
        frame: &FigureFrame<'_>,
        plan: &LineFramePlan,
    ) -> Option<Self> {
        if renderer.backdrop.is_some()
            || renderer.info.sample_count != 4
            || u64::from(renderer.width) * u64::from(renderer.height) * 16 > 32 * 1024 * 1024
        {
            return None;
        }
        let first = frame.items.first()?;
        let FigurePrimitive::Stroke(index) = first.primitive else {
            return None;
        };
        let request = frame.strokes.get(index as usize)?;
        let line = request.line;
        let style = line.style();
        let count = u32::try_from(line.data().len()).ok()?;
        let item = plan.items().first()?;
        if first.clip.is_some()
            || count < 262144
            || style.color[3] != 1.
            || item.id != line.id()
            || item.dash
            || item.cap == LineCap::Round
            || item.join == LineJoin::Round
            || item.runs.len() != 1
            || item.runs[0] != (0..count)
        {
            return None;
        }
        let key = Key {
            id: line.id(),
            count,
            style,
            appearance: request.appearance,
            view: request.view,
            background: renderer.background_srgb8,
        };
        let revision = line.revisions().data;
        let mut next = Self {
            key,
            revision,
            edit: 0..0,
            layer: None,
            build: false,
        };
        let Some(old) = previous.filter(|old| old.key == next.key) else {
            return Some(next);
        };
        let Some(edit) = edit_window(line, old.revision, &old.edit) else {
            return Some(next);
        };
        if edit == old.edit {
            next.layer = old.layer;
            next.build = next.layer.is_none();
        }
        next.edit = edit;
        Some(next)
    }

    pub(super) fn allocate(&mut self, renderer: &OffscreenRenderer) -> Result<(), RenderError> {
        if self.build {
            self.layer = Some(Backdrop::new(
                &renderer.device,
                renderer.width,
                renderer.height,
                1,
            )?);
        }
        Ok(())
    }

    pub(super) fn foreground(&self) -> Range<u32> {
        if self.edit.is_empty() {
            return 0..0;
        }
        // Include the joins at both unchanged neighbours. The one repeated
        // edge on either side is opaque and has the same sample colour.
        self.edit.start.saturating_sub(3)..self.edit.end.saturating_add(3).min(self.key.count)
    }

    pub(super) fn populate(
        &self,
        renderer: &OffscreenRenderer,
        encoder: &mut wgpu::CommandEncoder,
        plan: &LineFramePlan,
    ) -> Result<u64, RenderError> {
        let Some(layer) = self.layer.as_ref().filter(|_| self.build) else {
            return Ok(0);
        };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("PlotQ stable stroke samples"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &layer.view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(renderer.background),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        let mut draws = 0;
        // A short strip can emit a join at its boundary using the next
        // resident node. Keep both immediate neighbours out of the cache.
        let right = if self.edit.is_empty() {
            0
        } else {
            self.edit.end.saturating_add(1).min(self.key.count)
        };
        for r in [0..self.edit.start.saturating_sub(1), right..self.key.count] {
            if r.len() >= 2 {
                draws += renderer.line.encode_opaque_span(&mut pass, plan, r)?;
            }
        }
        Ok(draws)
    }
}

// A new window must survive another compatible frame before its texture is
// built. Jumping edits and whole-buffer replacements therefore keep drawing
// directly. Point zero is the f64 anchor and cannot be part of a patch.
fn edit_window(line: &Line2D, previous: Revision, active: &Range<u32>) -> Option<Range<u32>> {
    if line.revisions().data == previous {
        return Some(active.clone());
    }
    let change = line.patch_since(previous)?;
    if change.start == 0 || change.len() > 16_384 {
        return None;
    }
    let start = change.start as u32;
    let end = change.end as u32;
    if active.start <= start && active.end >= end {
        return Some(active.clone());
    }
    let count = line.data().len() as u32;
    Some(start.saturating_sub(4096)..end.saturating_add(4096).min(count))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::LineData;

    #[test]
    fn reuse_requires_a_contained_edit_from_the_last_submission()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut line = Line2D::new(
            LineId::new(1),
            LineData::from_points(vec![[0., 0.]; 32000]),
            LineStyle::default(),
        )?;
        let first = line.revisions().data;
        line.replace_range(8000, &[[1., 0.]])?;
        let window = edit_window(&line, first, &(0..0)).ok_or("missing first edit")?;
        assert_eq!(window, 3904..12097);
        let second = line.revisions().data;
        line.replace_range(12096, &[[2., 0.]])?;
        assert_eq!(edit_window(&line, second, &window), Some(window.clone()));
        assert_eq!(edit_window(&line, first, &window), None);
        let third = line.revisions().data;
        line.replace_range(12097, &[[3., 0.]])?;
        assert_ne!(edit_window(&line, third, &window), Some(window.clone()));
        let fourth = line.revisions().data;
        line.replace_range(0, &[[1., 1.]])?;
        assert_eq!(edit_window(&line, fourth, &(0..4097)), None);
        Ok(())
    }
}
