use super::ModelError;
mod samples;
#[cfg(feature = "gpu")]
pub(crate) use samples::SampleAxis;

/// One f64 coordinate pair in data space, before scale/transform processing.
pub type Point2 = [f64; 2];

/// Stable identity assigned by the owning session, which must ensure uniqueness.
///
/// A standalone line does not allocate IDs or detect duplicates across lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LineId(u64);

impl LineId {
    /// Wrap a session-assigned ID. All u64 values are valid.
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    /// Return the session-assigned integer.
    pub const fn value(self) -> u64 {
        self.0
    }
}

/// Monotonic per-line commit stamp. Initial committed input has revision zero.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Revision(u64);

impl Revision {
    /// Return the numeric stamp; revisions are scoped to a particular line.
    pub const fn value(self) -> u64 {
        self.0
    }

    /// Wrap an already validated commit stamp.
    ///
    /// This is crate-internal so sibling model types can advance their own
    /// revision sequences without exposing unchecked construction publicly.
    pub(crate) const fn from_committed(value: u64) -> Self {
        Self(value)
    }
}

/// Owned f64 input; the committed model exposes read-only slices.
///
/// NaN and infinity are preserved as path breaks. Empty and singleton inputs
/// are accepted; the initial solid-line geometry emits no edge for them.
/// No f32 conversion or implicit filtering occurs at this boundary.
#[derive(Debug, Default)]
pub struct LineData {
    points: Vec<Point2>,
    samples: Option<Box<samples::Samples>>,
}

impl LineData {
    /// Transfer ownership of an existing allocation without copying its points.
    pub fn from_points(points: Vec<Point2>) -> Self {
        Self {
            points,
            samples: None,
        }
    }

    /// Copy separate X/Y arrays into interleaved storage after checking lengths.
    ///
    /// O(n) allocation/copy is explicit. Prefer `from_points` for owned input.
    pub fn from_xy(x: &[f64], y: &[f64]) -> Result<Self, ModelError> {
        if x.len() != y.len() {
            return Err(ModelError::CoordinateLengthMismatch {
                x: x.len(),
                y: y.len(),
            });
        }
        Ok(Self::from_points(
            x.iter().zip(y).map(|(&x, &y)| [x, y]).collect(),
        ))
    }

    /// Borrow committed XY. Sampled inputs lazily expand once per revision.
    pub fn points(&self) -> &[Point2] {
        self.samples.as_ref().map_or(&self.points, |s| s.points())
    }
}

/// Initial solid-stroke input. Width is in points (1/72 inch), never pixels.
///
/// RGBA is unpremultiplied sRGB in [0, 1]. Device/linear color conversion is a
/// renderer responsibility. This subset excludes markers, dashes, caps, joins,
/// clipping, zorder and arbitrary transforms; no default renderer exists yet.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LineStyle {
    /// Unpremultiplied sRGB red, green, blue and alpha.
    pub color: [f32; 4],
    /// Finite nonnegative typographic width; zero produces no stroke.
    pub width_points: f64,
    /// Explicit visibility without removing input data.
    pub visible: bool,
}

impl Default for LineStyle {
    fn default() -> Self {
        Self {
            color: [0.0, 0.0, 0.0, 1.0],
            width_points: 1.0,
            visible: true,
        }
    }
}

impl LineStyle {
    fn validate(self) -> Result<(), ModelError> {
        if !self.width_points.is_finite() || self.width_points < 0.0 {
            return Err(ModelError::InvalidWidth {
                value: self.width_points,
            });
        }
        for (channel, value) in self.color.into_iter().enumerate() {
            if !value.is_finite() || !(0.0..=1.0).contains(&value) {
                return Err(ModelError::InvalidColorChannel { channel, value });
            }
        }
        Ok(())
    }
}

/// Last successful commit and the commit at which each input class changed.
///
/// Stamps describe inputs, not cached geometry or GPU completion. Compare them
/// within the same line; a renderer must track its own last-consumed stamps.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct LineRevisions {
    /// Latest committed transaction.
    pub commit: Revision,
    /// Latest commit that replaced data, including same-value replacement.
    pub data: Revision,
    /// Latest commit that changed style values.
    pub style: Revision,
}

/// A consumed, optimistic transaction against one line.
///
/// Omitted fields retain their committed values. Supplying data always marks
/// data dirty without an O(n) equality scan; identical style is a no-op.
/// Rejected updates are consumed and their owned data is dropped.
#[derive(Debug)]
pub struct LineUpdate {
    expected: Revision,
    data: Option<LineData>,
    style: Option<LineStyle>,
}

impl LineUpdate {
    /// Begin an update based on the line's observed commit revision.
    pub fn new(expected: Revision) -> Self {
        Self {
            expected,
            data: None,
            style: None,
        }
    }

    /// Replace the full data allocation at the next successful commit.
    pub fn with_data(mut self, data: LineData) -> Self {
        self.data = Some(data);
        self
    }

    /// Replace the complete initial style subset at the next successful commit.
    pub fn with_style(mut self, style: LineStyle) -> Self {
        self.style = Some(style);
        self
    }
}

/// Authoritative single-line input. Reads observe the latest successful commit.
///
/// `&mut self` serializes commits. Frame-wide atomicity, immutable asynchronous
/// snapshots, ID allocation and deletion belong to a future session layer.
#[derive(Debug)]
pub struct Line2D {
    id: LineId,
    data: LineData,
    style: LineStyle,
    revisions: LineRevisions,
    patch: Option<(Revision, std::ops::Range<usize>)>,
}

impl Line2D {
    /// Commit initial owned input at revision zero after validating style.
    pub fn new(id: LineId, data: LineData, style: LineStyle) -> Result<Self, ModelError> {
        style.validate()?;
        Ok(Self {
            id,
            data,
            style,
            revisions: LineRevisions::default(),
            patch: None,
        })
    }

    /// Return this line's session-assigned identity.
    pub fn id(&self) -> LineId {
        self.id
    }

    /// Borrow current committed input without copying or rebuilding geometry.
    pub fn data(&self) -> &LineData {
        &self.data
    }

    /// Read current committed style.
    pub fn style(&self) -> LineStyle {
        self.style
    }

    /// Read commit and invalidation stamps.
    pub fn revisions(&self) -> LineRevisions {
        self.revisions
    }

    /// Overwrite a contiguous range in place. Even empty edits check the start.
    pub fn replace_range(&mut self, start: usize, points: &[Point2]) -> Result<(), ModelError> {
        let end = start
            .checked_add(points.len())
            .ok_or(ModelError::InvalidPointRange)?;
        if end > self.data.len() {
            return Err(ModelError::InvalidPointRange);
        }
        if points.is_empty() {
            return Ok(());
        }
        let next = self.next_revision()?;
        let sampled = self.data.samples.is_some();
        self.data.expand();
        self.data.points[start..end].copy_from_slice(points);
        self.patch = (!sampled).then_some((self.revisions.data, start..end));
        self.revisions.commit = next;
        self.revisions.data = next;
        Ok(())
    }

    /// Append without copying the existing prefix when capacity permits.
    pub fn append_points(&mut self, points: &[Point2]) -> Result<(), ModelError> {
        if points.is_empty() {
            return Ok(());
        }
        let next = self.next_revision()?;
        if self.data.samples.is_some() {
            let mut all = Vec::new();
            all.try_reserve(self.data.len().saturating_add(points.len()))
                .map_err(|_| ModelError::PointAllocationFailed)?;
            all.extend_from_slice(self.data.points());
            self.data = LineData::from_points(all);
        }
        self.data
            .points
            .try_reserve(points.len())
            .map_err(|_| ModelError::PointAllocationFailed)?;
        self.data.points.extend_from_slice(points);
        self.patch = None;
        self.revisions.commit = next;
        self.revisions.data = next;
        Ok(())
    }

    #[cfg(feature = "gpu")]
    pub(crate) fn patch_since(&self, revision: Revision) -> Option<std::ops::Range<usize>> {
        let (base, range) = self.patch.as_ref()?;
        (*base == revision).then(|| range.clone())
    }

    fn next_revision(&self) -> Result<Revision, ModelError> {
        self.revisions
            .commit
            .0
            .checked_add(1)
            .map(Revision)
            .ok_or(ModelError::RevisionExhausted { line: self.id })
    }

    /// Validate and atomically apply one update, returning the resulting stamps.
    ///
    /// Conflict checks, style validation and overflow checks precede mutation.
    /// Errors preserve all committed state. Empty/identical-style updates retain
    /// the current revision, but still reject stale callers. Data moves in O(1);
    /// dropping the replaced allocation may involve allocator work.
    pub fn commit(&mut self, update: LineUpdate) -> Result<LineRevisions, ModelError> {
        if update.expected != self.revisions.commit {
            return Err(ModelError::RevisionConflict {
                line: self.id,
                expected: update.expected,
                actual: self.revisions.commit,
            });
        }
        if let Some(style) = update.style {
            style.validate()?;
        }
        let data_changed = update.data.is_some();
        let style_changed = update.style.is_some_and(|style| style != self.style);
        if !data_changed && !style_changed {
            return Ok(self.revisions);
        }
        let next = self.next_revision()?;

        if let Some(data) = update.data {
            self.patch = None;
            self.data = data;
            self.revisions.data = next;
        }
        if style_changed {
            // Validation above and this branch both concern the same Copy value.
            if let Some(style) = update.style {
                self.style = style;
                self.revisions.style = next;
            }
        }
        self.revisions.commit = next;
        Ok(self.revisions)
    }
}
