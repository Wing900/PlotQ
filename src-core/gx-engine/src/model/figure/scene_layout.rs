//! Owned 3D viewport and demanded axis-label declarations.
use super::{Domain, Domains, FigureInputError, FigureSnapshot, ViewId, declarations::Declaration};
use crate::model::composition::ViewKind;
use std::sync::Arc;

/// Input coordinate system for a scene's viewport calculation.
#[derive(Clone, Debug)]
pub enum SceneViewport {
    /// Standard bottom-left axes extent and projected view interval.
    Axes {
        /// Bottom-left display-pixel extent: x0, y0, x1, y1.
        axes: [f64; 4],
        /// Projected extent: x0, y0, x1, y1.
        projected: [f64; 4],
    },
    /// Already-declared native projection bounds; clipping belongs to FramePlan.
    Bounds([[f64; 2]; 2]),
}

impl SceneViewport {
    fn same_input(&self, other: &Self) -> bool {
        fn same(a: &[f64], b: &[f64]) -> bool {
            a.iter().zip(b).all(|(a, b)| a.to_bits() == b.to_bits())
        }
        match (self, other) {
            (
                Self::Axes {
                    axes: a,
                    projected: p,
                },
                Self::Axes {
                    axes: b,
                    projected: q,
                },
            ) => same(a, b) && same(p, q),
            (Self::Bounds(a), Self::Bounds(b)) => a.iter().zip(b).all(|(a, b)| same(a, b)),
            _ => false,
        }
    }
}

/// One demanded label, copied at the Python ownership boundary.
#[derive(Clone, Debug)]
pub struct SceneAxisLabel {
    /// XYZ index, validated by the declaration receiver.
    pub axis: usize,
    /// Immutable label content.
    pub text: Arc<str>,
    /// Font size in points; the Figure text authority supplies the font face.
    pub size: f64,
    /// RGBA channel values used by the existing renderer color conversion.
    pub color: [f32; 4],
}

/// Stable layout input; transient geometry-update commands are kept in FramePlan.
#[derive(Clone, Debug)]
pub struct SceneLayoutInput {
    /// Viewport intent, before native pixel mapping.
    pub viewport: SceneViewport,
    /// Whether the fixed-corner axes are requested.
    pub enabled: bool,
    /// Demanded label metadata, in painter order; hidden labels are not validated.
    pub labels: Arc<[SceneAxisLabel]>,
}

impl SceneLayoutInput {
    /// Domains affected by replacing this declaration. Color changes do not
    /// change layout or font stamps; viewports do not change font stamps.
    pub fn changes_from(&self, old: &Self) -> Domains {
        let same_axes = self.labels.len() == old.labels.len()
            && self
                .labels
                .iter()
                .zip(old.labels.iter())
                .all(|(a, b)| a.axis == b.axis);
        let same_font = same_axes
            && self
                .labels
                .iter()
                .zip(old.labels.iter())
                .all(|(a, b)| a.size.to_bits() == b.size.to_bits());
        let same_style = same_axes
            && self.labels.iter().zip(old.labels.iter()).all(|(a, b)| {
                a.color
                    .iter()
                    .zip(b.color)
                    .all(|(a, b)| a.to_bits() == b.to_bits())
            });
        let same_layout = same_font
            && self.enabled == old.enabled
            && self.viewport.same_input(&old.viewport)
            && self
                .labels
                .iter()
                .zip(old.labels.iter())
                .all(|(a, b)| a.text == b.text);
        let mut changes = Domains::NONE;
        if !same_layout {
            changes = changes.union(Domains::one(Domain::Layout));
        }
        if !same_font {
            changes = changes.union(Domains::one(Domain::Font));
        }
        if !same_style {
            changes = changes.union(Domains::one(Domain::Style));
        }
        changes
    }
}

impl FigureSnapshot<Declaration> {
    /// Read layout from the same immutable snapshot as the scene's camera.
    pub fn scene_layout(
        &self,
        id: ViewId,
    ) -> Result<&super::scene_layout::SceneLayoutInput, FigureInputError> {
        match self.get(id).map(|entry| entry.input()) {
            Some(Declaration::View(view)) if view.kind == ViewKind::Scene3d => view
                .scene_layout
                .as_deref()
                .ok_or(FigureInputError::Identity(id)),
            _ => Err(FigureInputError::Identity(id)),
        }
    }
}
