//! Label visibility and deterministic degradation.
//!
//! Two labels on the same axis collide when their boxes overlap along the
//! spine direction. The pass keeps labels in a fixed priority order and hides
//! the ones that would overlap an already kept label. Priority is:
//!
//! 1. ticks whose value is inside the view interval,
//! 2. then distance from the view centre (closer wins),
//! 3. then ascending data value.
//!
//! The order is total and depends only on the tick values and the view, so the
//! same input always yields the same mask. No randomness, no hash iteration
//! order, no dependence on insertion order.
//!
//! When even the kept set does not fit, the caller lowers tick density and
//! runs another round; this module never invents a different layout on its own.

use super::margins::Box2;

/// One label box plus the data value it belongs to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LabelBox {
    /// Tick value in data space.
    pub value: f64,
    /// Box in PlotQ display pixels.
    pub bounds: Box2,
}

/// Whether two boxes overlap by more than `tolerance_px` on both axes.
///
/// A gap of exactly `tolerance_px` counts as no overlap, so a caller can
/// require a minimum separation by passing it as the tolerance.
pub fn overlaps(a: Box2, b: Box2, tolerance_px: f64) -> bool {
    let overlap_x = (a.max_x.min(b.max_x) - a.min_x.max(b.min_x)) > tolerance_px;
    let overlap_y = (a.max_y.min(b.max_y) - a.min_y.max(b.min_y)) > tolerance_px;
    overlap_x && overlap_y
}

/// Reason a label was hidden.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HideReason {
    /// The tick value lies outside the view interval.
    OutsideView,
    /// The label would overlap a label that was kept.
    Collision,
    /// The density reduction pass dropped this tick before placement.
    DensityReduced,
}

impl HideReason {
    /// Stable lowercase name for evidence.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::OutsideView => "outside_view",
            Self::Collision => "collision",
            Self::DensityReduced => "density_reduced",
        }
    }
}

/// Visibility of every label of one axis.
#[derive(Debug, Clone, PartialEq)]
pub struct VisibilityMask {
    visible: Vec<bool>,
    reasons: Vec<Option<HideReason>>,
    hidden_by_collision: usize,
}

impl VisibilityMask {
    /// Build a mask from per-label decisions.
    pub fn new(visible: Vec<bool>, reasons: Vec<Option<HideReason>>) -> Self {
        let hidden_by_collision = reasons
            .iter()
            .filter(|reason| **reason == Some(HideReason::Collision))
            .count();
        Self {
            visible,
            reasons,
            hidden_by_collision,
        }
    }

    /// Whether label `index` is drawn.
    pub fn is_visible(&self, index: usize) -> bool {
        self.visible.get(index).copied().unwrap_or(false)
    }

    /// Reason label `index` is hidden, or `None` when it is visible.
    pub fn reason(&self, index: usize) -> Option<HideReason> {
        self.reasons.get(index).copied().flatten()
    }

    /// Number of labels hidden because of a collision.
    pub fn hidden_by_collision(&self) -> usize {
        self.hidden_by_collision
    }

    /// Number of visible labels.
    pub fn visible_count(&self) -> usize {
        self.visible.iter().filter(|visible| **visible).count()
    }

    /// Number of labels in the mask.
    pub fn len(&self) -> usize {
        self.visible.len()
    }

    /// Whether the mask holds no labels.
    pub fn is_empty(&self) -> bool {
        self.visible.is_empty()
    }

    /// Per-label visibility, in tick order.
    pub fn as_slice(&self) -> &[bool] {
        &self.visible
    }
}

/// Decide visibility for one axis.
///
/// `boxes` are in ascending data order, matching the locator output.
/// `in_view` marks ticks the official visibility rule keeps. `tolerance_px` is
/// the minimum gap two kept labels must have.
pub fn resolve(
    boxes: &[LabelBox],
    in_view: &[bool],
    view_center: f64,
    tolerance_px: f64,
) -> VisibilityMask {
    let mut visible = vec![false; boxes.len()];
    let mut reasons: Vec<Option<HideReason>> = boxes
        .iter()
        .enumerate()
        .map(|(index, _)| {
            if in_view.get(index).copied().unwrap_or(false) {
                None
            } else {
                Some(HideReason::OutsideView)
            }
        })
        .collect();

    let mut order: Vec<usize> = boxes
        .iter()
        .enumerate()
        .filter(|(index, _)| in_view.get(*index).copied().unwrap_or(false))
        .map(|(index, _)| index)
        .collect();
    order.sort_by(|a, b| {
        let da = (boxes[*a].value - view_center).abs();
        let db = (boxes[*b].value - view_center).abs();
        da.partial_cmp(&db)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| {
                boxes[*a]
                    .value
                    .partial_cmp(&boxes[*b].value)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .then_with(|| a.cmp(b))
    });

    let mut kept: Vec<usize> = Vec::with_capacity(order.len());
    for index in order {
        let box_b = boxes[index].bounds;
        let collides = kept
            .iter()
            .any(|other| overlaps(boxes[*other].bounds, box_b, tolerance_px));
        if collides {
            reasons[index] = Some(HideReason::Collision);
        } else {
            visible[index] = true;
            kept.push(index);
        }
    }

    VisibilityMask::new(visible, reasons)
}

/// Reduce a located tick set to a lower density.
///
/// Keeps every `stride`-th tick starting from the tick closest to the view
/// centre, so the centre stays labelled and the reduction is symmetric. The
/// result keeps ascending data order.
pub fn reduce_density<T: Copy>(
    ticks: &[T],
    view_center: f64,
    value_of: impl Fn(&T) -> f64,
    stride: usize,
) -> Vec<T> {
    if stride <= 1 || ticks.is_empty() {
        return ticks.to_vec();
    }
    let center_index = ticks
        .iter()
        .enumerate()
        .min_by(|(ia, a), (ib, b)| {
            (value_of(a) - view_center)
                .abs()
                .partial_cmp(&(value_of(b) - view_center).abs())
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| ia.cmp(ib))
        })
        .map(|(index, _)| index)
        .unwrap_or(0);

    let mut kept = Vec::with_capacity(ticks.len() / stride + 1);
    let mut offset = center_index % stride;
    while offset < ticks.len() {
        kept.push(ticks[offset]);
        offset += stride;
    }
    kept
}
