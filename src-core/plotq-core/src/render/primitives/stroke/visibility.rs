//! Conservative envelope of visible segments, in the original point buffer.
use super::{LineAppearance, LineCap, LineJoin, LineView, PreparedLine};
use std::ops::Range;

const STEP: usize = 1024;

#[derive(Debug)]
pub(super) struct Bounds {
    min: [f32; 2],
    max: [f32; 2],
}

impl Bounds {
    fn include(&mut self, p: [f32; 2]) {
        for (i, v) in p.into_iter().enumerate() {
            self.min[i] = self.min[i].min(v);
            self.max[i] = self.max[i].max(v);
        }
    }

    pub(super) fn build(points: &[[f32; 2]], runs: &[Range<u32>]) -> Vec<Self> {
        let mut blocks = Vec::new();
        if runs.len() != 1 || !super::indexed::eligible(&runs[0]) {
            return blocks;
        }
        // Optional acceleration: allocation failure leaves full drawing intact.
        if blocks
            .try_reserve_exact((points.len() - 1).div_ceil(STEP))
            .is_err()
        {
            return blocks;
        }
        for start in (0..points.len() - 1).step_by(STEP) {
            let mut b = Self {
                min: points[start],
                max: points[start],
            };
            for &p in &points[start + 1..=(start + STEP).min(points.len() - 1)] {
                b.include(p);
            }
            blocks.push(b);
        }
        blocks
    }

    // Boundary points belong to both blocks. Widening keeps a one-point edit
    // local, even when the old point was an extremum.
    pub(super) fn extend(blocks: &mut [Self], start: usize, points: &[[f32; 2]]) {
        if blocks.is_empty() {
            return;
        }
        for (index, &point) in (start..).zip(points) {
            if let Some(b) = blocks.get_mut(index / STEP) {
                b.include(point);
            }
            if index > 0 && index.is_multiple_of(STEP) {
                blocks[index / STEP - 1].include(point);
            }
        }
    }
}

impl PreparedLine {
    pub(super) fn visible_span(
        &self,
        view: &LineView,
        size: [u32; 2],
        half_width: f32,
        style: LineAppearance,
    ) -> Option<Range<u32>> {
        if (self.blocks.is_empty() && self.axis.is_none())
            || style.cap == LineCap::Round
            || style.join == LineJoin::Round
        {
            return None;
        }
        let scale = view.scale().map(|v| v as f32);
        let offset = view.anchor_offset(self.anchor()).map(|v| v as f32);
        // Square caps project up to sqrt(2) radii. Allow two extra pixels
        // for raster samples and rounding at the viewport boundary.
        let margin = 2.0 + half_width * style.miter_limit.max(2.);
        if let Some(axis) = &self.axis {
            let n = self.point_count();
            let ascending = (axis.step > 0.) == (scale[0] > 0.);
            let lower = |edge: f32| {
                let (mut lo, mut hi) = (0, n);
                while lo < hi {
                    let mid = (lo + hi) / 2;
                    let x = axis
                        .cached
                        .as_ref()
                        .map_or_else(|| mid as f32 * axis.step as f32, |xs| xs[mid]);
                    let screen = (x + offset[0]) * scale[0];
                    if (ascending && screen < edge) || (!ascending && screen > edge) {
                        lo = mid + 1;
                    } else {
                        hi = mid;
                    }
                }
                lo
            };
            let a = lower(-margin);
            let b = lower(size[0] as f32 + margin);
            return Some(a.min(b).saturating_sub(2) as u32..(a.max(b) + 2).min(n) as u32);
        }
        let visible = |bounds: &Bounds| {
            (0..2).all(|axis| {
                let a = (bounds.min[axis] + offset[axis]) * scale[axis];
                let b = (bounds.max[axis] + offset[axis]) * scale[axis];
                !a.is_finite()
                    || !b.is_finite()
                    || (a.max(b) >= -margin && a.min(b) <= size[axis] as f32 + margin)
            })
        };
        let Some(first) = self.blocks.iter().position(visible) else {
            return Some(0..0);
        };
        let last = self.blocks.iter().rposition(visible)?;
        // Keep neighbours for joins. Original run ids still determine caps.
        let start = (first * STEP).saturating_sub(1);
        let end = ((last + 1) * STEP + 2).min(self.point_count());
        Some(start as u32..end as u32)
    }
}
