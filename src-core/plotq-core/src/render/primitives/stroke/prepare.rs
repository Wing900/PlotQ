use std::ops::Range;

use crate::geometry::finite_runs;
use crate::model::{Line2D, LineId, Revision};
use crate::solve::LinearTransform;

use super::LineError;

/// f64 view parameters and DPI for one GPU line draw.
///
/// The mapping itself remains [`LinearTransform`]; this wrapper adds the DPI
/// needed for point-to-pixel width conversion and keeps the line route from
/// depending on any render device.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LineView {
    transform: LinearTransform,
    dpi: f64,
}

impl LineView {
    /// Wrap an existing f64 transform and validate the DPI.
    pub fn new(transform: LinearTransform, dpi: f64) -> Result<Self, LineError> {
        if !dpi.is_finite() || dpi <= 0.0 {
            return Err(LineError::InvalidConfiguration { name: "dpi" });
        }
        Ok(Self { transform, dpi })
    }

    /// Build a linear view from explicit ranges and physical viewport pixels.
    pub fn from_ranges(
        x: [f64; 2],
        y: [f64; 2],
        viewport: [f64; 2],
        dpi: f64,
    ) -> Result<Self, LineError> {
        let transform = LinearTransform::new(x, y, viewport)?;
        Self::new(transform, dpi)
    }

    /// Return the f64 data-to-display mapping.
    pub fn transform(&self) -> LinearTransform {
        self.transform
    }

    /// Return the DPI used for point-to-pixel width conversion.
    pub fn dpi(&self) -> f64 {
        self.dpi
    }

    /// Convert a typographic width in points to physical pixels.
    ///
    /// The first version uses a constant screen-space width per line. A zero
    /// point width returns zero (no stroke). Negative or non-finite widths and
    /// f32 quantization above 0.01 px are rejected.
    pub fn width_px(&self, width_points: f64) -> Result<f32, LineError> {
        if !width_points.is_finite() || width_points < 0.0 {
            return Err(LineError::InvalidConfiguration {
                name: "width_points",
            });
        }
        if width_points == 0.0 {
            return Ok(0.0);
        }
        let width_px = width_points / 72.0 * self.dpi;
        if !width_px.is_finite() || width_px <= 0.0 {
            return Err(LineError::InvalidConfiguration {
                name: "width_points",
            });
        }
        let encoded = width_px as f32;
        let error_px = (f64::from(encoded) - width_px).abs();
        if !encoded.is_finite() || error_px > 0.01 {
            return Err(LineError::PrecisionBudgetExceeded {
                error_px,
                budget_px: 0.01,
            });
        }
        Ok(encoded)
    }

    /// Return signed display pixels per data unit for each axis.
    ///
    /// The view constructor rejects a zero span. An extremely small but finite
    /// span can still make this value non-finite; preparation rejects such a
    /// view instead of silently clamping it.
    pub fn scale(&self) -> [f64; 2] {
        let span = self.transform.data_span();
        let viewport = self.transform.viewport();
        [viewport[0] / span[0], viewport[1] / span[1]]
    }

    /// Return `anchor - data_origin` in data units.
    ///
    /// The subtraction is done in f64 on the CPU. It does not promise that the
    /// resulting value fits the f32 uniform budget; preparation checks that.
    pub fn anchor_offset(&self, anchor: [f64; 2]) -> [f64; 2] {
        let origin = self.transform.data_origin();
        [anchor[0] - origin[0], anchor[1] - origin[1]]
    }
}

/// Logical limits for one CPU preparation pass.
#[derive(Debug, Clone, Copy)]
pub struct PrepareLimits {
    /// Maximum input point count, including non-finite break points.
    pub max_points: usize,
    /// Maximum estimated anchor/local f32 error in display pixels.
    pub max_error_px: f64,
}

impl Default for PrepareLimits {
    fn default() -> Self {
        Self {
            max_points: 1_000_000,
            max_error_px: 0.01,
        }
    }
}

impl PrepareLimits {
    fn validate(self) -> Result<Self, LineError> {
        if self.max_points == 0 || self.max_points > u32::MAX as usize {
            return Err(LineError::InvalidConfiguration { name: "max_points" });
        }
        if !self.max_error_px.is_finite() || self.max_error_px <= 0.0 {
            return Err(LineError::InvalidConfiguration {
                name: "max_error_px",
            });
        }
        Ok(self)
    }
}

/// Estimated precision cost of one prepared line under a particular view.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LinePrecision {
    /// Largest encoded local coordinate magnitude projected to pixels.
    pub local_span_px: [f64; 2],
    /// f64 anchor offset from the view origin projected to pixels.
    pub anchor_offset_px: [f64; 2],
    /// Conservative f32 relative-error estimate, in display pixels.
    pub estimated_error_px: f64,
    /// Configured maximum error in display pixels.
    pub budget_px: f64,
}

/// CPU-owned point encoding for one committed data revision.
///
/// Points are `f32(p - anchor)` in data space. Runs are ranges into the compact
/// point array, so a non-finite input break never joins two runs. The f64
/// anchor and f64 source data remain authoritative; this type is only the
/// upload-ready encoding boundary.
#[derive(Debug)]
pub struct PreparedLine {
    // Only used by the private solid path. Public prepare always returns XY.
    pub(super) axis: Option<std::sync::Arc<crate::model::SampleAxis>>,
    pub(super) blocks: Vec<super::visibility::Bounds>,
    data_revision: Revision,
    anchor: [f64; 2],
    points: Vec<[f32; 2]>,
    runs: Vec<Range<u32>>,
    max_abs_local: [f64; 2],
    data_total_length: f64,
}

impl PreparedLine {
    /// Return the committed data revision consumed by this encoding.
    pub fn data_revision(&self) -> Revision {
        self.data_revision
    }

    /// Return the f64 data-space anchor.
    pub fn anchor(&self) -> [f64; 2] {
        self.anchor
    }

    /// Borrow anchor-local f32 points in data units.
    pub fn points(&self) -> &[[f32; 2]] {
        &self.points
    }

    /// Borrow finite run ranges into [`Self::points`].
    pub fn runs(&self) -> &[Range<u32>] {
        &self.runs
    }

    /// Return the compact point count.
    pub fn point_count(&self) -> usize {
        self.runs.last().map_or(0, |r| r.end as usize)
    }

    /// Return the largest absolute f64 local component before f32 encoding.
    pub fn max_abs_local(&self) -> [f64; 2] {
        self.max_abs_local
    }

    /// Return the summed f64 data-space length of all finite runs.
    ///
    /// Adjacent duplicate points contribute zero. This cached scalar bounds
    /// screen-space dash work for a given view without a per-view point scan;
    /// it is not a rendered length and never substitutes for GPU screen-space
    /// segment lengths.
    pub fn data_total_length(&self) -> f64 {
        self.data_total_length
    }

    /// Estimate f32 encoding error for a view without scanning points.
    ///
    /// This is a guard, not a proof of total GPU precision. It combines the
    /// cached local extent, the f64 anchor offset and a conservative f32
    /// relative-error bound. A non-finite intermediate is budget failure.
    pub fn precision_for(
        &self,
        view: &LineView,
        budget_px: f64,
    ) -> Result<LinePrecision, LineError> {
        if !budget_px.is_finite() || budget_px <= 0.0 {
            return Err(LineError::InvalidConfiguration {
                name: "precision budget",
            });
        }
        if self.point_count() == 0 {
            return Ok(LinePrecision {
                local_span_px: [0.0, 0.0],
                anchor_offset_px: [0.0, 0.0],
                estimated_error_px: 0.0,
                budget_px,
            });
        }
        encoding_precision(self.anchor, self.max_abs_local, view, budget_px)
    }
}

/// Shared conservative precision guard for cached and fused point encodings.
pub(crate) fn encoding_precision(
    anchor: [f64; 2],
    max_abs_local: [f64; 2],
    view: &LineView,
    budget_px: f64,
) -> Result<LinePrecision, LineError> {
    if !budget_px.is_finite() || budget_px <= 0.0 {
        return Err(LineError::InvalidConfiguration {
            name: "precision budget",
        });
    }
    let scale = view.scale();
    if !scale.iter().all(|value| value.is_finite()) {
        return Err(LineError::PrecisionBudgetExceeded {
            error_px: f64::INFINITY,
            budget_px,
        });
    }
    let anchor_offset = view.anchor_offset(anchor);
    let mut local_span_px = [0.0; 2];
    let mut anchor_offset_px = [0.0; 2];
    for axis in 0..2 {
        local_span_px[axis] = (max_abs_local[axis] * scale[axis]).abs();
        anchor_offset_px[axis] = (anchor_offset[axis] * scale[axis]).abs();
        if !local_span_px[axis].is_finite() || !anchor_offset_px[axis].is_finite() {
            return Err(LineError::PrecisionBudgetExceeded {
                error_px: f64::INFINITY,
                budget_px,
            });
        }
    }
    let relative = f64::from(f32::EPSILON);
    let estimated_error_px =
        (local_span_px[0] + local_span_px[1] + anchor_offset_px[0] + anchor_offset_px[1])
            * relative;
    if estimated_error_px > budget_px {
        return Err(LineError::PrecisionBudgetExceeded {
            error_px: estimated_error_px,
            budget_px,
        });
    }
    Ok(LinePrecision {
        local_span_px,
        anchor_offset_px,
        estimated_error_px,
        budget_px,
    })
}

/// Result of one prepare call, with data and view invalidation separated.
#[derive(Debug)]
pub struct PrepareOutcome<'a> {
    /// Current prepared encoding.
    pub prepared: &'a PreparedLine,
    /// Whether this call re-scanned and re-encoded the committed data.
    pub data_changed: bool,
    /// Whether the supplied f64 view differs from the previous prepare call.
    pub view_changed: bool,
    /// Number of source points scanned on this call. View-only calls report 0.
    pub scanned_points: usize,
}

/// Reusable CPU preparation cache bound to one `LineId`.
///
/// The first prepare binds the cache to the line's ID. A different ID resets
/// the data/view/precision cache and rebuilds. Reusing the same ID for a
/// different `Line2D` object is outside the model identity contract; create a
/// new preparer in that case.
#[derive(Debug, Default)]
pub struct LinePreparer {
    limits: PrepareLimits,
    line_id: Option<LineId>,
    data_revision: Option<Revision>,
    last_view: Option<LineView>,
    prepared: Option<PreparedLine>,
    last_precision: Option<LinePrecision>,
    // Local edits preserve a conservative extent and defer exact dash length.
    solid_only: bool,
}

impl LinePreparer {
    /// A source index is also a GPU index only when neither version was compacted.
    /// The caller checks the new count after preparation. Point zero sets the anchor.
    pub(super) fn resident_patch(
        &self,
        line: &Line2D,
        resident: Option<Revision>,
    ) -> Option<Range<usize>> {
        let old = self.prepared.as_ref()?;
        let revision = resident?;
        if self.line_id != Some(line.id())
            || old.data_revision() != revision
            || old.point_count() != line.data().len()
        {
            return None;
        }
        line.patch_since(revision).filter(|range| range.start > 0)
    }

    /// Return the logical limits this cache validates against.
    pub fn limits(&self) -> PrepareLimits {
        self.limits
    }

    /// Validate logical limits and create an empty preparation cache.
    pub fn new(limits: PrepareLimits) -> Result<Self, LineError> {
        Ok(Self {
            limits: limits.validate()?,
            ..Self::default()
        })
    }

    /// Borrow the precision result from the most recent successful prepare.
    pub fn last_precision(&self) -> Option<LinePrecision> {
        self.last_precision
    }

    /// Return the line identity currently bound to this cache, if any.
    pub fn line_id(&self) -> Option<LineId> {
        self.line_id
    }

    /// Prepare or reuse points for one line and view.
    ///
    /// A data revision change performs the only O(N) scan and f32 conversion.
    /// A view-only change uses cached local extents and the f64 anchor offset;
    /// it does not walk the input points or upload points. A different
    /// `LineId` resets the cache before preparing.
    pub fn prepare(
        &mut self,
        line: &Line2D,
        view: &LineView,
    ) -> Result<PrepareOutcome<'_>, LineError> {
        self.prepare_draw(line, view, false)
    }

    /// Only solid draws can skip the exact path length. Public preparation
    /// and dash draws always rebuild after a solid-only patch.
    pub(super) fn prepare_draw(
        &mut self,
        line: &Line2D,
        view: &LineView,
        solid: bool,
    ) -> Result<PrepareOutcome<'_>, LineError> {
        let identity_changed = self.line_id != Some(line.id());
        if identity_changed {
            self.line_id = Some(line.id());
            self.data_revision = None;
            self.prepared = None;
            self.last_view = None;
            self.last_precision = None;
        }
        let wants_samples = solid && line.data().packed_samples().is_some();
        let layout_changed = self
            .prepared
            .as_ref()
            .is_some_and(|p| p.axis.is_some() != wants_samples);
        let data_changed = layout_changed || self.data_revision != Some(line.revisions().data);
        let view_changed = self.last_view != Some(*view);
        let mut scanned_points = 0;
        let budget = self.limits.max_error_px;
        let patch = if solid && data_changed && !view_changed && !layout_changed && !wants_samples {
            self.resident_patch(line, self.data_revision)
        } else {
            None
        };
        let patched = patch.and_then(|range| {
            let prepared = self.prepared.as_mut()?;
            let count = range.len();
            let precision = prepared.patch_solid(line, range, view, budget)?;
            scanned_points = count;
            Some(precision)
        });
        let precision = if let Some(precision) = patched {
            self.solid_only = true;
            precision
        } else if data_changed || (self.solid_only && !solid) {
            scanned_points = line.data().len();
            self.rebuild(line, view, solid)?
        } else {
            let prepared = self
                .prepared
                .as_ref()
                .ok_or(LineError::InvalidConfiguration {
                    name: "prepared line cache",
                })?;
            match prepared.precision_for(view, budget) {
                // A former extremum may have moved inward. Recheck the exact
                // extent before reporting a precision failure on zoom.
                Err(_) if self.solid_only => {
                    scanned_points = line.data().len();
                    self.rebuild(line, view, solid)?
                }
                result => result?,
            }
        };
        self.data_revision = Some(line.revisions().data);
        self.last_view = Some(*view);
        self.last_precision = Some(precision);
        let prepared = self
            .prepared
            .as_ref()
            .ok_or(LineError::InvalidConfiguration {
                name: "prepared line cache",
            })?;
        Ok(PrepareOutcome {
            prepared,
            data_changed,
            view_changed,
            scanned_points,
        })
    }
    fn rebuild(
        &mut self,
        line: &Line2D,
        view: &LineView,
        solid: bool,
    ) -> Result<LinePrecision, LineError> {
        // Recycle only obsolete storage. On failure the old revision cannot be reused.
        let storage = if solid && self.data_revision != Some(line.revisions().data) {
            self.data_revision = None;
            self.last_precision = None;
            self.prepared.take().map(|p| p.points).unwrap_or_default()
        } else {
            Vec::new()
        };
        let (mut prepared, precision) = if solid {
            PreparedLine::build::<false>(line, view, self.limits, storage)?
        } else {
            PreparedLine::build::<true>(line, view, self.limits, storage)?
        };
        if solid && prepared.axis.is_none() {
            prepared.blocks = super::visibility::Bounds::build(&prepared.points, &prepared.runs);
        }
        self.prepared = Some(prepared);
        self.solid_only = solid;
        Ok(precision)
    }
}

impl PreparedLine {
    /// The previous view already validated every unchanged point. Validate
    /// both seams and the interior before committing any bytes to the cache.
    fn patch_solid(
        &mut self,
        line: &Line2D,
        range: Range<usize>,
        view: &LineView,
        budget: f64,
    ) -> Option<LinePrecision> {
        let source = &line.data().points()[range.clone()];
        let mut previous = self.points[range.start - 1];
        let mut extent = self.max_abs_local;
        let scale = view.scale();
        let anchor = self.anchor;
        let local = |p: &[f64; 2]| [p[0] - anchor[0], p[1] - anchor[1]];
        for p in source {
            let delta = local(p);
            let encoded = delta.map(|v| v as f32);
            if previous == encoded {
                return None;
            }
            for axis in 0..2 {
                let error = (f64::from(encoded[axis]) - delta[axis]).abs() * scale[axis].abs();
                if !error.is_finite() || error > budget {
                    return None;
                }
                extent[axis] = extent[axis].max(delta[axis].abs());
            }
            previous = encoded;
        }
        if self.points.get(range.end) == Some(&previous) {
            return None;
        }
        let precision = encoding_precision(anchor, extent, view, budget).ok()?;
        for (dst, p) in self.points[range.clone()].iter_mut().zip(source) {
            *dst = local(p).map(|v| v as f32);
        }
        super::visibility::Bounds::extend(&mut self.blocks, range.start, &self.points[range]);
        self.max_abs_local = extent;
        self.data_revision = line.revisions().data;
        Some(precision)
    }

    /// Build the prepared encoding for one line and view.
    ///
    /// This is the only O(N) scan in the line route. It reads the authoritative
    /// f64 points, encodes `f32(p - anchor)` and records the finite runs.
    fn build<const LENGTH: bool>(
        line: &Line2D,
        view: &LineView,
        limits: PrepareLimits,
        mut points: Vec<[f32; 2]>,
    ) -> Result<(Self, LinePrecision), LineError> {
        let limits = limits.validate()?;
        if line.data().len() > limits.max_points {
            return Err(LineError::LimitExceeded {
                resource: "input points",
                required: line.data().len() as u64,
                limit: limits.max_points as u64,
            });
        }
        let scale = view.scale();
        if !scale.iter().all(|value| value.is_finite()) {
            return Err(LineError::PrecisionBudgetExceeded {
                error_px: f64::INFINITY,
                budget_px: limits.max_error_px,
            });
        }
        if !LENGTH && let Some((axis, y)) = line.data().packed_samples() {
            let anchor = [axis.origin, y[0]];
            let extent = y
                .iter()
                .map(|v| (v - anchor[1]).abs().to_bits())
                .max()
                .unwrap_or(0);
            let max_abs_local = [axis.extent, f64::from_bits(extent)];
            if max_abs_local[1] > f32::MAX as f64 {
                return Err(LineError::PrecisionBudgetExceeded {
                    error_px: f64::INFINITY,
                    budget_px: limits.max_error_px,
                });
            }
            let precision = encoding_precision(anchor, max_abs_local, view, limits.max_error_px)?;
            return Ok((
                Self {
                    axis: Some(axis.clone()),
                    blocks: Vec::new(),
                    points: Vec::new(),
                    data_revision: line.revisions().data,
                    anchor,
                    runs: std::iter::once(0..y.len() as u32).collect(),
                    max_abs_local,
                    data_total_length: 0.,
                },
                precision,
            ));
        }
        let source_points = line.data().points();
        points.clear();
        points
            .try_reserve(source_points.len())
            .map_err(|_| LineError::AllocationFailed)?;
        let mut runs = Vec::new();
        // Only speculate for large solid lines. A failed pass rescans the input.
        const DENSE_MIN_POINTS: usize = 32 * 1024;
        let scan = if !LENGTH
            && source_points.len() >= DENSE_MIN_POINTS
            && let Ok(end) = u32::try_from(source_points.len())
            && let Some(scan) = dense_run(source_points, scale, limits.max_error_px, &mut points)
        {
            runs.try_reserve(1)
                .map_err(|_| LineError::AllocationFailed)?;
            runs.push(0..end);
            scan
        } else {
            encode_points::<LENGTH>(line.data(), scale, limits, &mut points, &mut runs)?
        };
        let prepared = Self {
            axis: None,
            blocks: Vec::new(),
            data_revision: line.revisions().data,
            anchor: scan.anchor,
            points,
            runs,
            max_abs_local: scan.max_abs_local,
            data_total_length: scan.data_total_length,
        };
        let precision = prepared.precision_for(view, limits.max_error_px)?;
        Ok((prepared, precision))
    }
}

/// What one point-encoding scan produced besides the points themselves.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PointScan {
    /// f64 data-space anchor the local coordinates are relative to.
    pub(crate) anchor: [f64; 2],
    /// Largest absolute f64 local component before f32 encoding.
    pub(crate) max_abs_local: [f64; 2],
    /// Summed f64 length when requested for dash or public preparation.
    pub(crate) data_total_length: f64,
}

/// Encode one line's f64 points into anchor-local f32 points and finite runs.
///
/// This is the shared precision kernel. The per-line path
/// ([`PreparedLine::build`]) and the fused batch path both call it, so the
/// anchor choice, the duplicate collapse, the run splitting and the error
/// budget are one implementation. It appends to `points` and `runs` without
/// clearing them, so a caller can encode several lines into one buffer.
///
/// The anchor is the first finite point of the line, matching the per-line
/// path exactly. `scale` is display pixels per data unit and is used only for
/// the error check.
pub(crate) fn encode_points<const LENGTH: bool>(
    data: &crate::model::LineData,
    scale: [f64; 2],
    limits: PrepareLimits,
    points: &mut Vec<[f32; 2]>,
    runs: &mut Vec<Range<u32>>,
) -> Result<PointScan, LineError> {
    let mut source_runs = finite_runs(data);
    let first = source_runs.next();
    let anchor = first.map(|run| run[0]).unwrap_or([0.0, 0.0]);
    let mut max_abs_local = [0.0_f64; 2];
    let mut data_total_length = 0.0_f64;
    for run in first.into_iter().chain(source_runs) {
        let start = points.len();
        let mut last_encoded: Option<[f32; 2]> = None;
        let mut previous_source: Option<[f64; 2]> = None;
        for point in run {
            if LENGTH && let Some(previous) = previous_source {
                data_total_length += (point[0] - previous[0]).hypot(point[1] - previous[1]);
            }
            previous_source = Some(*point);
            let local = [point[0] - anchor[0], point[1] - anchor[1]];
            if !local.iter().all(|value| value.is_finite()) {
                return Err(LineError::PrecisionBudgetExceeded {
                    error_px: f64::INFINITY,
                    budget_px: limits.max_error_px,
                });
            }
            let encoded = [local[0] as f32, local[1] as f32];
            if !encoded.iter().all(|value| value.is_finite()) {
                return Err(LineError::PrecisionBudgetExceeded {
                    error_px: f64::INFINITY,
                    budget_px: limits.max_error_px,
                });
            }
            for axis in 0..2 {
                max_abs_local[axis] = max_abs_local[axis].max(local[axis].abs());
                let error_px = (f64::from(encoded[axis]) - local[axis]).abs() * scale[axis].abs();
                if !error_px.is_finite() || error_px > limits.max_error_px {
                    return Err(LineError::PrecisionBudgetExceeded {
                        error_px,
                        budget_px: limits.max_error_px,
                    });
                }
            }
            if last_encoded == Some(encoded) {
                continue;
            }
            last_encoded = Some(encoded);
            points.push(encoded);
        }
        let end = points.len();
        if end - start >= 2 {
            let start = u32::try_from(start).map_err(|_| LineError::LimitExceeded {
                resource: "points",
                required: start as u64,
                limit: u64::from(u32::MAX),
            })?;
            let end = u32::try_from(end).map_err(|_| LineError::LimitExceeded {
                resource: "points",
                required: end as u64,
                limit: u64::from(u32::MAX),
            })?;
            runs.try_reserve(1)
                .map_err(|_| LineError::AllocationFailed)?;
            runs.push(start..end);
        } else {
            points.truncate(start);
        }
    }
    Ok(PointScan {
        anchor,
        max_abs_local,
        data_total_length,
    })
}

/// Speculatively encode a single finite run. Keep all error reporting and
/// compaction in the general encoder if any lane fails validation.
fn dense_run(
    source: &[[f64; 2]],
    scale: [f64; 2],
    budget: f64,
    points: &mut Vec<[f32; 2]>,
) -> Option<PointScan> {
    let anchor = source[0];
    points.resize(source.len(), [0.; 2]);
    let encode = |src: &[[f64; 2]], dst: &mut [[f32; 2]]| {
        let mut max = [0u64; 2];
        let mut invalid = false;
        let mut previous = [f32::INFINITY; 2];
        for (p, out) in src.iter().zip(dst) {
            for axis in 0..2 {
                let value = p[axis] - anchor[axis];
                let encoded = value as f32;
                out[axis] = encoded;
                max[axis] = max[axis].max(value.abs().to_bits());
                let error = (f64::from(encoded) - value).abs() * scale[axis].abs();
                invalid |= !error.is_finite() | (error > budget);
            }
            invalid |= previous == *out;
            previous = *out;
        }
        (!invalid).then_some(max)
    };
    let workers = if source.len() >= 131072 {
        std::thread::available_parallelism().map_or(1, |n| n.get().min(4))
    } else {
        1
    };
    let chunk = source.len().div_ceil(workers);
    let result = if workers == 1 {
        encode(source, points)
    } else {
        std::thread::scope(|scope| {
            let mut pieces = source.chunks(chunk).zip(points.chunks_mut(chunk));
            let (src, out) = pieces.next()?;
            let mut jobs = Vec::new();
            for (input, output) in pieces {
                jobs.push(
                    std::thread::Builder::new()
                        .spawn_scoped(scope, move || encode(input, output))
                        .ok()?,
                );
            }
            let mut max = encode(src, out)?;
            for job in jobs {
                let other = job.join().ok()??;
                for axis in 0..2 {
                    max[axis] = max[axis].max(other[axis]);
                }
            }
            Some(max)
        })
    };
    let Some(max) = result.filter(|_| {
        (chunk..points.len())
            .step_by(chunk)
            .all(|i| points[i - 1] != points[i])
    }) else {
        points.clear();
        return None;
    };
    Some(PointScan {
        anchor,
        max_abs_local: max.map(f64::from_bits),
        data_total_length: 0.,
    })
}
