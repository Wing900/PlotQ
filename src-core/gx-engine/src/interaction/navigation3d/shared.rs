use super::NavigationError;
use crate::model::figure::ViewId;

/// Shared view_init state writes; ordinary attributes produce no limits callback.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CameraAction {
    /// Standard view_init resets only the initiating Axes distance.
    ResetSourceDistance {
        /// Initiating view identity.
        view: ViewId,
        /// Standard distance after view_init.
        distance: f64,
    },
    /// Publish orientation and vertical axis to a shared-view member.
    SetAngles {
        /// Destination identity.
        view: ViewId,
        /// Elevation, azimuth and roll in degrees.
        angles: [f64; 3],
        /// Standard X/Y/Z vertical-axis index.
        vertical_axis: u8,
    },
}

/// Expand shared camera changes without copying source distance to siblings.
/// The facade uses state writes, not recursive calls to public view_init.
pub fn shared_camera_actions(
    source: ViewId,
    angles: [f64; 3],
    vertical_axis: u8,
    group: &[ViewId],
) -> Result<Vec<CameraAction>, NavigationError> {
    if source.owner == 0
        || source.generation == 0
        || vertical_axis > 2
        || !angles.into_iter().all(f64::is_finite)
    {
        return Err(NavigationError::SharedGroup);
    }
    let mut seen = std::collections::HashSet::new();
    seen.try_reserve(group.len())
        .map_err(|_| NavigationError::Allocation)?;
    for &view in group {
        if view.owner == 0 || view.generation == 0 || !seen.insert(view) {
            return Err(NavigationError::SharedGroup);
        }
    }
    let mut actions = Vec::new();
    actions
        .try_reserve(
            group
                .len()
                .checked_add(2)
                .ok_or(NavigationError::Allocation)?,
        )
        .map_err(|_| NavigationError::Allocation)?;
    actions.push(CameraAction::ResetSourceDistance {
        view: source,
        distance: 10.0,
    });
    actions.push(CameraAction::SetAngles {
        view: source,
        angles,
        vertical_axis,
    });
    actions.extend(
        group
            .iter()
            .copied()
            .filter(|view| *view != source)
            .map(|view| CameraAction::SetAngles {
                view,
                angles,
                vertical_axis,
            }),
    );
    Ok(actions)
}

/// Ordered range mutation/callback boundary. The facade executes these in order;
/// callbacks may query intermediate state just as with standard axis setters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RangeAction {
    /// Install native limits with the caller's explicit autoscale intent.
    Set {
        /// Exact destination identity.
        view: ViewId,
        /// X/Y/Z index.
        axis: usize,
        /// Directed data limits.
        limits: [f64; 2],
        /// None preserves the current autoscale setting.
        autoscale: Option<bool>,
    },
    /// Emit the coordinate-specific public limits-changed callback.
    Notify {
        /// Callback owner.
        view: ViewId,
        /// X/Y/Z index.
        axis: usize,
    },
    /// Standard shared-axis changes request draw_idle on a different Figure.
    DrawIdle {
        /// Foreign Figure's participating view.
        view: ViewId,
    },
}

/// Expand XYZ updates in standard setter order: source set/notify, each sibling
/// set/notify (and cross-Figure draw_idle), then the next coordinate. Group order
/// is explicit input supplied by the authoritative shared-owner registry.
pub fn shared_range_actions(
    source: ViewId,
    limits: [[f64; 2]; 3],
    groups: [&[ViewId]; 3],
    autoscale: Option<bool>,
) -> Result<Vec<RangeAction>, NavigationError> {
    if source.owner == 0
        || source.generation == 0
        || !limits.into_iter().flatten().all(f64::is_finite)
    {
        return Err(NavigationError::SharedGroup);
    }
    let capacity = groups
        .iter()
        .try_fold(6usize, |sum, group| {
            group
                .len()
                .checked_mul(3)
                .and_then(|count| sum.checked_add(count))
        })
        .ok_or(NavigationError::Allocation)?;
    let mut actions = Vec::new();
    actions
        .try_reserve(capacity)
        .map_err(|_| NavigationError::Allocation)?;
    for axis in 0..3 {
        let mut seen = std::collections::HashSet::new();
        seen.try_reserve(groups[axis].len())
            .map_err(|_| NavigationError::Allocation)?;
        for &view in groups[axis] {
            if view.owner == 0 || view.generation == 0 || !seen.insert(view) {
                return Err(NavigationError::SharedGroup);
            }
        }
        actions.push(RangeAction::Set {
            view: source,
            axis,
            limits: limits[axis],
            autoscale,
        });
        actions.push(RangeAction::Notify { view: source, axis });
        for &view in groups[axis] {
            if view == source {
                continue;
            }
            actions.push(RangeAction::Set {
                view,
                axis,
                limits: limits[axis],
                autoscale,
            });
            actions.push(RangeAction::Notify { view, axis });
            if view.owner != source.owner {
                actions.push(RangeAction::DrawIdle { view });
            }
        }
    }
    Ok(actions)
}
