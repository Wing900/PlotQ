//! Internal CPU-owned session storage for the Python ABI.
//!
//! No Python references or device objects live here. Optional admission budgets
//! are caller policy; absent budgets impose no binding-defined quantity ceiling.

use std::collections::HashMap;
use std::fmt;

use matplotlib_gx_core::model::{
    Line2D, LineData, LineId, LineRevisions, LineStyle, LineUpdate, ModelError, Point2,
};

/// Recoverable failures before a session operation publishes committed state.
#[derive(Debug, PartialEq)]
pub enum StoreError {
    /// The session has permanently closed.
    Closed,
    /// A queried or updated identity is not live in this session.
    UnknownLine(u64),
    /// A client supplied an obsolete line revision.
    Conflict {
        /// Session-local line identity.
        line: u64,
        /// Client's expected commit stamp.
        expected: u64,
        /// Current committed stamp.
        actual: u64,
    },
    /// An explicit caller-supplied admission budget was exceeded.
    Quota {
        /// Either lines or points.
        resource: &'static str,
        /// Requested live quantity after this operation.
        requested: usize,
        /// Configured maximum, including an explicit zero.
        limit: usize,
    },
    /// A count, byte length, identity or revision cannot advance safely.
    Exhausted(&'static str),
    /// The existing core model rejected input before mutation.
    InvalidModel(ModelError),
    /// Fallible registry allocation failed; no new identity was consumed.
    Allocation,
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Closed => write!(f, "line session is closed"),
            Self::UnknownLine(id) => write!(f, "unknown line {id}"),
            Self::Conflict {
                line,
                expected,
                actual,
            } => write!(
                f,
                "line {line} revision conflict: expected {expected}, actual {actual}"
            ),
            Self::Quota {
                resource,
                requested,
                limit,
            } => {
                write!(
                    f,
                    "explicit {resource} budget exceeded: {requested} > {limit}"
                )
            }
            Self::Exhausted(resource) => write!(f, "{resource} exhausted"),
            Self::InvalidModel(error) => write!(f, "{error}"),
            Self::Allocation => write!(f, "line registry allocation failed"),
        }
    }
}

impl std::error::Error for StoreError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::InvalidModel(error) => Some(error),
            _ => None,
        }
    }
}

/// CPU registry counts, independent of process RSS or GPU resource completion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoreStats {
    /// Closed sessions retain only historical accepted-byte accounting.
    pub closed: bool,
    /// Number of live owned line models.
    pub live_lines: usize,
    /// Total number of coordinate pairs in live line models.
    pub live_points: usize,
    /// Cumulative successfully accepted coordinate payload, sixteen bytes/point.
    ///
    /// Counts payload admission, not physical copies or GPU uploads. Creation
    /// and data replacement add bytes; style, remove and close do not.
    pub accepted_data_bytes: u64,
}

/// Session-scoped identities and owned core Line2D models.
///
/// Operations require exclusive Rust access to serialize commits. Preflight is
/// read-only: the ABI must keep exclusive session access between its preflight,
/// NumPy copy and final operation. Final operations validate again, so preflight
/// is not a transferable authorization token.
#[derive(Debug)]
pub struct LineStore {
    lines: HashMap<u64, Line2D>,
    next_id: Option<u64>,
    max_lines: Option<usize>,
    max_points: Option<usize>,
    live_points: usize,
    accepted_data_bytes: u64,
    closed: bool,
}

impl LineStore {
    /// Create an empty session with optional explicit nonnegative budgets.
    ///
    /// None means no caller-configured ceiling. Some(0) is valid. This creates
    /// no GPU device and allocates no point payload or registry capacity.
    pub fn new(max_lines: Option<usize>, max_points: Option<usize>) -> Result<Self, StoreError> {
        Ok(Self {
            lines: HashMap::new(),
            next_id: Some(0),
            max_lines,
            max_points,
            live_points: 0,
            accepted_data_bytes: 0,
            closed: false,
        })
    }

    /// Validate creation before the ABI allocates/copies a coordinate payload.
    pub fn preflight_create(&self, n: usize, style: LineStyle) -> Result<(), StoreError> {
        self.require_open()?;
        self.next_id.ok_or(StoreError::Exhausted("line identity"))?;
        validate_style(style)?;
        let count = self
            .lines
            .len()
            .checked_add(1)
            .ok_or(StoreError::Exhausted("live line count"))?;
        check_budget("lines", count, self.max_lines)?;
        self.points_after(0, Some(n))?;
        self.bytes_after(Some(n))?;
        Ok(())
    }

    /// Move owned coordinates into a new core line at revision zero.
    ///
    /// The ABI calls preflight before its fallible data copy. This entry accepts
    /// already-owned input and reserves the map slot before publishing anything.
    pub fn create(&mut self, points: Vec<Point2>, style: LineStyle) -> Result<u64, StoreError> {
        self.preflight_create(points.len(), style)?;
        let id = self.next_id.ok_or(StoreError::Exhausted("line identity"))?;
        let live_points = self.points_after(0, Some(points.len()))?;
        let accepted_data_bytes = self.bytes_after(Some(points.len()))?;
        self.lines
            .try_reserve(1)
            .map_err(|_| StoreError::Allocation)?;
        let line = Line2D::new(LineId::new(id), LineData::from_points(points), style)
            .map_err(StoreError::InvalidModel)?;
        self.lines.insert(id, line);
        self.next_id = id.checked_add(1);
        self.live_points = live_points;
        self.accepted_data_bytes = accepted_data_bytes;
        Ok(id)
    }

    /// Check revision, style, post-replacement live count and payload arithmetic.
    ///
    /// This performs no coordinate scan or allocation. Expected revisions are
    /// checked even for otherwise empty/no-op updates.
    pub fn preflight_update(
        &self,
        id: u64,
        expected: u64,
        n: Option<usize>,
        style: Option<LineStyle>,
    ) -> Result<(), StoreError> {
        let line = self.get(id)?;
        let actual = line.revisions().commit.value();
        if expected != actual {
            return Err(StoreError::Conflict {
                line: id,
                expected,
                actual,
            });
        }
        if let Some(style) = style {
            validate_style(style)?;
        }
        if (n.is_some() || style.is_some_and(|value| value != line.style())) && actual == u64::MAX {
            return Err(StoreError::Exhausted("line revision"));
        }
        self.points_after(line.data().points().len(), n)?;
        self.bytes_after(n)?;
        Ok(())
    }

    /// Commit supplied data/style through the core's existing atomic update.
    ///
    /// Omitted fields are retained; even same-value data advances its stamp.
    /// Style-only updates never clone or scan the coordinate payload.
    pub fn update(
        &mut self,
        id: u64,
        expected: u64,
        points: Option<Vec<Point2>>,
        style: Option<LineStyle>,
    ) -> Result<LineRevisions, StoreError> {
        let n = points.as_ref().map(Vec::len);
        self.preflight_update(id, expected, n, style)?;
        let old_len = self.get(id)?.data().points().len();
        let live_points = self.points_after(old_len, n)?;
        let accepted_data_bytes = self.bytes_after(n)?;
        let line = self.lines.get_mut(&id).ok_or(StoreError::UnknownLine(id))?;
        let mut update = LineUpdate::new(line.revisions().commit);
        if let Some(points) = points {
            update = update.with_data(LineData::from_points(points));
        }
        if let Some(style) = style {
            update = update.with_style(style);
        }
        let revisions = line.commit(update).map_err(StoreError::InvalidModel)?;
        self.live_points = live_points;
        self.accepted_data_bytes = accepted_data_bytes;
        Ok(revisions)
    }

    /// Borrow a live committed model without copying data.
    pub fn get(&self, id: u64) -> Result<&Line2D, StoreError> {
        self.require_open()?;
        self.lines.get(&id).ok_or(StoreError::UnknownLine(id))
    }

    /// Remove a model and its payload, returning false for an unknown live ID.
    ///
    /// Retired identities are never reused. A closed session still returns an
    /// error rather than treating operations as successful no-ops.
    pub fn remove(&mut self, id: u64) -> Result<bool, StoreError> {
        self.require_open()?;
        if let Some(line) = self.lines.remove(&id) {
            self.live_points -= line.data().points().len();
            Ok(true)
        } else {
            Ok(false)
        }
    }

    /// Permanently close, dropping owned models and registry allocations.
    ///
    /// Idempotent; historical accepted-byte count remains observable in stats.
    pub fn close(&mut self) {
        self.lines = HashMap::new();
        self.live_points = 0;
        self.closed = true;
    }

    /// Inspect CPU counts, including after close; no coordinate traversal.
    pub fn stats(&self) -> StoreStats {
        StoreStats {
            closed: self.closed,
            live_lines: self.lines.len(),
            live_points: self.live_points,
            accepted_data_bytes: self.accepted_data_bytes,
        }
    }

    fn require_open(&self) -> Result<(), StoreError> {
        if self.closed {
            Err(StoreError::Closed)
        } else {
            Ok(())
        }
    }

    fn points_after(&self, old: usize, n: Option<usize>) -> Result<usize, StoreError> {
        let count = match n {
            Some(n) => self
                .live_points
                .checked_sub(old)
                .and_then(|remaining| remaining.checked_add(n))
                .ok_or(StoreError::Exhausted("live point count"))?,
            None => self.live_points,
        };
        check_budget("points", count, self.max_points)?;
        Ok(count)
    }

    fn bytes_after(&self, n: Option<usize>) -> Result<u64, StoreError> {
        let bytes = n.map_or(Ok(0), payload_bytes)?;
        self.accepted_data_bytes
            .checked_add(bytes)
            .ok_or(StoreError::Exhausted("accepted data bytes"))
    }
}

fn validate_style(style: LineStyle) -> Result<(), StoreError> {
    // Use the single existing numeric validator; the empty Vec allocates no
    // payload, and no user coordinates are inspected here.
    Line2D::new(LineId::new(0), LineData::default(), style)
        .map(|_| ())
        .map_err(StoreError::InvalidModel)
}

fn check_budget(
    resource: &'static str,
    requested: usize,
    limit: Option<usize>,
) -> Result<(), StoreError> {
    if let Some(limit) = limit
        && requested > limit
    {
        return Err(StoreError::Quota {
            resource,
            requested,
            limit,
        });
    }
    Ok(())
}

fn payload_bytes(n: usize) -> Result<u64, StoreError> {
    // Vec allocation cannot exceed isize::MAX bytes even when usize is wider.
    n.checked_mul(std::mem::size_of::<Point2>())
        .filter(|bytes| *bytes <= isize::MAX as usize)
        .and_then(|bytes| u64::try_from(bytes).ok())
        .ok_or(StoreError::Exhausted("coordinate byte count"))
}

#[cfg(test)]
#[path = "store_tests.rs"]
mod tests;
