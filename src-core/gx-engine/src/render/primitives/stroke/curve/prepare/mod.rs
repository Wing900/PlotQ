//! CPU command validation, anchor/local encoding and capacity planning for the
//! GPU curve flattening pass.
//!
//! The CPU never samples or subdivides a curve. It converts `Path2D` commands
//! into cubic control records, encodes them relative to one f64 anchor and
//! computes a conservative per-command segment bound from the screen-space
//! second derivative. The GPU counts leaves with a screen-space flatness test,
//! prefix-sums them and emits the polyline; the CPU bound only sizes resident
//! buffers and is checked again on the GPU before any draw is enabled.

#[cfg(test)]
use std::ops::Range;

use crate::model::{Path2D, PathCommand, PathId, Revision};

use super::super::prepare::LinePrecision;
use super::super::{LineError, LineView};

mod bounds;
mod precision;
mod topology;
use super::types::{CurveCommand, CurveLimits, CurveTolerance};
use precision::{encode_point, estimate_precision};

/// CPU-owned, upload-ready curve preparation for one committed revision.
#[derive(Debug)]
pub struct PreparedCurve {
    data_revision: Revision,
    anchor: [f64; 2],
    commands: Vec<CurveCommand>,
    bounds: Vec<u32>,
    cap_points: Vec<[f32; 2]>,
    run_count: u32,
    closed_run_count: u32,
    point_capacity: u32,
    max_abs_local: [f64; 2],
    capacity_scale: [f64; 2],
    tolerance_px: f64,
    max_depth: u32,
    max_segments_per_curve: u32,
    /// Source commands scanned by the build that produced this encoding.
    #[allow(dead_code)]
    scanned_commands: usize,
}

impl PreparedCurve {
    /// Return the committed data revision consumed by this encoding.
    pub fn data_revision(&self) -> Revision {
        self.data_revision
    }

    /// Return the f64 data-space anchor.
    pub fn anchor(&self) -> [f64; 2] {
        self.anchor
    }

    /// Borrow upload-ready command records.
    pub fn commands(&self) -> &[CurveCommand] {
        &self.commands
    }

    /// Borrow per-command conservative leaf bounds.
    pub fn bounds(&self) -> &[u32] {
        &self.bounds
    }

    /// Borrow the round-cap endpoint buffer (two points per run).
    pub fn cap_points(&self) -> &[[f32; 2]] {
        &self.cap_points
    }

    /// Number of finite runs, open and closed.
    pub fn run_count(&self) -> u32 {
        self.run_count
    }

    /// Number of runs emitted as closed subpaths.
    pub fn closed_run_count(&self) -> u32 {
        self.closed_run_count
    }

    /// Command count.
    pub fn command_count(&self) -> u32 {
        u32::try_from(self.commands.len()).unwrap_or(u32::MAX)
    }

    /// Planned maximum generated point count.
    pub fn point_capacity(&self) -> u32 {
        self.point_capacity
    }

    /// Tolerance used for the current segment bounds.
    pub fn tolerance_px(&self) -> f64 {
        self.tolerance_px
    }

    /// Subdivision depth limit used for the current segment bounds.
    pub fn max_depth(&self) -> u32 {
        self.max_depth
    }

    /// Per-command leaf limit used for the current segment bounds.
    pub fn max_segments_per_curve(&self) -> u32 {
        self.max_segments_per_curve
    }

    /// Estimate f32 encoding error for a view without scanning commands.
    pub fn precision_for(
        &self,
        view: &LineView,
        budget_px: f64,
    ) -> Result<LinePrecision, LineError> {
        estimate_precision(self.max_abs_local, self.anchor, view, budget_px)
    }
}

/// Result of one curve prepare call.
#[derive(Debug)]
pub struct PrepareCurveOutcome<'a> {
    /// Current prepared encoding.
    pub prepared: &'a PreparedCurve,
    /// Whether commands were re-encoded on this call.
    pub data_changed: bool,
    /// Whether the scale-dependent segment bounds were recomputed.
    pub capacity_changed: bool,
    /// Number of source commands scanned on this call.
    pub scanned_commands: usize,
}

/// Reusable CPU preparation cache bound to one `PathId`.
#[derive(Debug, Default)]
pub struct CurvePreparer {
    limits: CurveLimits,
    tolerance: CurveTolerance,
    path_id: Option<PathId>,
    data_revision: Option<Revision>,
    last_view: Option<LineView>,
    prepared: Option<PreparedCurve>,
    last_precision: Option<LinePrecision>,
}

impl CurvePreparer {
    /// Create a cache with explicit limits and tolerance.
    pub fn new(limits: CurveLimits, tolerance: CurveTolerance) -> Result<Self, LineError> {
        Ok(Self {
            limits: limits.validate()?,
            tolerance,
            ..Self::default()
        })
    }

    /// Prepare or reuse curve commands for one path and view.
    pub fn prepare(
        &mut self,
        path: &Path2D,
        view: &LineView,
        tolerance: CurveTolerance,
    ) -> Result<PrepareCurveOutcome<'_>, LineError> {
        let limits = self.limits.validate()?;
        if tolerance.max_error_px() != self.tolerance.max_error_px() {
            self.tolerance = tolerance;
        }
        let identity_changed = self.path_id != Some(path.id());
        if identity_changed {
            self.path_id = Some(path.id());
            self.data_revision = None;
            self.prepared = None;
            self.last_view = None;
            self.last_precision = None;
        }
        let data_changed = self.data_revision != Some(path.revisions().data);
        let scale = view.scale();
        if !scale.iter().all(|value| value.is_finite()) {
            return Err(LineError::PrecisionBudgetExceeded {
                error_px: f64::INFINITY,
                budget_px: limits.max_error_px,
            });
        }
        let scanned_commands = if data_changed { path.data().len() } else { 0 };
        let mut capacity_changed = false;
        if data_changed {
            let prepared = PreparedCurve::build(path, view, limits, tolerance)?;
            self.data_revision = Some(path.revisions().data);
            self.last_view = Some(*view);
            self.prepared = Some(prepared);
            capacity_changed = true;
        } else {
            let prepared = self
                .prepared
                .as_ref()
                .ok_or(LineError::InvalidConfiguration {
                    name: "prepared curve cache",
                })?;
            let needs_capacity = prepared.capacity_scale != scale
                || prepared.tolerance_px != tolerance.max_error_px()
                || prepared.max_depth != limits.max_subdivision_depth
                || prepared.max_segments_per_curve != limits.max_segments_per_curve;
            if needs_capacity {
                let prepared = self
                    .prepared
                    .take()
                    .ok_or(LineError::InvalidConfiguration {
                        name: "prepared curve cache",
                    })?;
                let rebuilt = prepared.with_capacity(view, limits, tolerance)?;
                self.prepared = Some(rebuilt);
                capacity_changed = true;
            }
            self.last_view = Some(*view);
        }
        let prepared = self
            .prepared
            .as_ref()
            .ok_or(LineError::InvalidConfiguration {
                name: "prepared curve cache",
            })?;
        let precision = prepared.precision_for(view, limits.max_error_px)?;
        self.last_precision = Some(precision);
        Ok(PrepareCurveOutcome {
            prepared,
            data_changed,
            capacity_changed,
            scanned_commands,
        })
    }
}

/// Borrow a run range in the prepared command list. Used by tests and
/// diagnostics; the GPU path uses the per-command run id and first flag.
#[cfg(test)]
pub(crate) fn run_range(commands: &[CurveCommand], run_id: u32) -> Range<usize> {
    let mut range: Option<Range<usize>> = None;
    for (index, command) in commands.iter().enumerate() {
        if command.run_id == run_id {
            match &mut range {
                Some(range) => range.end = index + 1,
                None => range = Some(index..index + 1),
            }
        }
    }
    range.unwrap_or(0..0)
}

#[cfg(test)]
mod tests;
