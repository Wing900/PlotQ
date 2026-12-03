//! Typed view/shared-range declarations and read-only native range queries.

use super::{FigureSnapshot, InputKind, SharedKind, SharedOwnerId, ViewId};
use crate::model::{Revision, composition::ViewKind};
use crate::solve::{
    AxisError, AxisRange,
    range::{self, DataBounds, RangeRequest, RangeSolution},
    scale::Scale,
};
use std::sync::Arc;

/// One coordinate dimension, independent of the displayed side of an axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Coordinate {
    /// Horizontal data coordinate.
    X,
    /// Vertical data coordinate.
    Y,
    /// Depth data coordinate.
    Z,
}

impl Coordinate {
    fn index(self) -> usize {
        match self {
            Self::X => 0,
            Self::Y => 1,
            Self::Z => 2,
        }
    }
}

/// Native summary reduced only when raw data is received or explicitly relimited.
#[derive(Clone, Debug, Default)]
pub struct AxisData {
    /// Finite limits and minimum strictly positive sample.
    pub bounds: DataBounds,
    /// Source sticky coordinates, retained in native ownership.
    pub sticky: Arc<[f64]>,
}

impl AxisData {
    /// Reduce data once at the input boundary; later queries use the summary.
    pub fn from_values(values: impl IntoIterator<Item = f64>, sticky: Arc<[f64]>) -> Self {
        Self {
            bounds: DataBounds::from_values(values),
            sticky,
        }
    }
}

/// Declaration common to both two- and three-dimensional view inputs.
#[derive(Clone, Debug)]
pub struct ViewDeclaration {
    /// Immutable adapter category for this identity generation.
    pub kind: ViewKind,
    /// Per-coordinate input summaries; 2D views leave Z empty.
    pub axes: [AxisData; 3],
    /// Owned render-camera declaration; absent until a 3D camera is supplied.
    pub camera: Option<Arc<super::cameras::CameraInput>>,
    /// Owned 3D viewport and axis label inputs.
    pub scene_layout: Option<Arc<super::scene_layout::SceneLayoutInput>>,
    /// Owned scene primitives, independent of GPU renderer lifetime.
    pub scene_geometry: Option<Arc<super::scene_geometry::SceneGeometryInput>>,
}

impl ViewDeclaration {
    /// A view with no data; suitable for initial native identity allocation.
    pub fn empty(kind: ViewKind) -> Self {
        Self {
            kind,
            axes: std::array::from_fn(|_| AxisData::default()),
            camera: None,
            scene_layout: None,
            scene_geometry: None,
        }
    }
}

/// One coordinate contributing data and stickies to a shared range owner.
#[derive(Clone, Copy, Debug)]
pub struct AxisMember {
    /// Exact native view identity.
    pub view: ViewId,
    /// Data coordinate used by this member.
    pub coordinate: Coordinate,
}

/// Owned shared-axis declaration; no view implicitly owns its lifetime.
#[derive(Clone, Debug)]
pub struct SharedRangeDeclaration {
    /// Contributing live view coordinates, including hidden views.
    pub members: Vec<AxisMember>,
    /// Current range intent, including inversion.
    pub current: AxisRange,
    /// Explicit autoscale intent.
    pub autoscale: bool,
    /// Preserve a user-set range for empty data.
    pub explicit_view: bool,
    /// Built-in linear/log scale.
    pub scale: Scale,
    /// Margin in transformed coordinates.
    pub margin: f64,
}

/// Declarations accepted by the native Figure controller.
#[derive(Clone, Debug)]
pub enum Declaration {
    /// A view and its input summaries.
    View(ViewDeclaration),
    /// A shared range input.
    SharedRange(SharedRangeDeclaration),
}

/// Range query is tied to a precise immutable input snapshot.
#[derive(Debug)]
pub struct RangeQuery {
    /// Snapshot revision; query consumers must not report it as frame acceptance.
    pub input_revision: Revision,
    /// Independent shared range identity.
    pub owner: SharedOwnerId,
    /// Native view result and warning diagnostics.
    pub solution: RangeSolution,
}

/// Typed declaration validation failure.
#[derive(Debug)]
pub enum QueryError {
    /// Missing/stale identity, or a declaration with the wrong owner category.
    Identity(ViewId),
    /// Z coordinate referenced on a 2D view.
    Coordinate(ViewId),
    /// Duplicate member would apply sticky inputs twice.
    DuplicateMember(ViewId),
    /// Native range policy rejected its numerical input.
    Range(AxisError),
    /// Query metadata allocation failed.
    Allocation,
}

impl std::fmt::Display for QueryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Figure range query: {self:?}")
    }
}
impl std::error::Error for QueryError {}

impl FigureSnapshot<Declaration> {
    /// Solve from retained summaries. This does not scan data arrays, mutate
    /// declarations, invoke callbacks, acknowledge dirty state or publish a frame.
    pub fn query_range(&self, owner: SharedOwnerId) -> Result<RangeQuery, QueryError> {
        let entry = self.get(owner.0).ok_or(QueryError::Identity(owner.0))?;
        if entry.kind() != InputKind::Shared(SharedKind::Range) {
            return Err(QueryError::Identity(owner.0));
        }
        let Declaration::SharedRange(request) = entry.input() else {
            return Err(QueryError::Identity(owner.0));
        };
        let mut bounds = DataBounds::default();
        let mut sticky = Vec::new();
        let mut members = std::collections::HashSet::new();
        members
            .try_reserve(request.members.len())
            .map_err(|_| QueryError::Allocation)?;
        for member in &request.members {
            if !members.insert((member.view, member.coordinate.index())) {
                return Err(QueryError::DuplicateMember(member.view));
            }
            let entry = self
                .get(member.view)
                .ok_or(QueryError::Identity(member.view))?;
            if entry.kind() != InputKind::View {
                return Err(QueryError::Identity(member.view));
            }
            let Declaration::View(view) = entry.input() else {
                return Err(QueryError::Identity(member.view));
            };
            if view.kind == ViewKind::Cartesian2d && member.coordinate == Coordinate::Z {
                return Err(QueryError::Coordinate(member.view));
            }
            let data = &view.axes[member.coordinate.index()];
            bounds.merge(data.bounds);
            sticky
                .try_reserve(data.sticky.len())
                .map_err(|_| QueryError::Allocation)?;
            sticky.extend_from_slice(&data.sticky);
        }
        let solution = range::autoscale(
            bounds,
            RangeRequest {
                current: request.current,
                autoscale: request.autoscale,
                explicit_view: request.explicit_view,
                scale: request.scale,
                margin: request.margin,
                sticky: &sticky,
            },
        )
        .map_err(QueryError::Range)?;
        Ok(RangeQuery {
            input_revision: self.revision(),
            owner,
            solution,
        })
    }
}
