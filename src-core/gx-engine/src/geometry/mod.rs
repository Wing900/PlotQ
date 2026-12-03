//! Data-space preparation independent of devices, Python and render resources.
//!
//! Finite-run segmentation and native marker selection live here. The deleted CPU/lyon stroke
//! tessellator is not replaced by a compatibility mesh or a hidden fallback;
//! GPU line preparation lives in [`crate::render::line`] under the `gpu`
//! feature.

use crate::model::{LineData, Point2};

/// Shared affine point evaluation with explicit source arithmetic order.
pub mod affine;

/// Iterate finite runs containing at least one solid-line edge, without copying.
///
/// Either non-finite coordinate breaks the path. Isolated points are skipped.
/// This only segments raw data; it does not apply scale-domain rules, clipping,
/// transforms, stroke expansion or simplification.
pub fn finite_runs(data: &LineData) -> impl Iterator<Item = &[Point2]> {
    data.points()
        .split(|point| !point[0].is_finite() || !point[1].is_finite())
        .filter(|run| run.len() >= 2)
}

/// Native marker sampling from source indices and display distances.
pub mod markevery;

/// Native batched vector-field geometry.
pub mod quiver;

/// Native 3D coordinate capture and perimeter triangulation.
pub mod scene3d;

/// Shared path command routing and simple-polygon validation.
pub mod path_codes;

/// Staged polygon ring selection and stroke seam construction.
pub mod path_outline;
