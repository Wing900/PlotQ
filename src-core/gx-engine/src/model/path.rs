//! Authoritative path input for the experimental GPU curve stroker.
//!
//! The command vocabulary mirrors the subset of Matplotlib 3.11.2 `Path` codes
//! that the current renderer supports: `MOVETO`, `LINETO`, `CURVE3`, `CURVE4`
//! and `CLOSEPOLY`. A closed subpath adds the straight closing segment back to
//! the subpath start, joins the seam with the configured join rule and emits no
//! end caps there, matching Agg 2.4 `conv_stroke` / `vcgen_stroke`.
//!
//! The model stores f64 command data and never converts, flattens or samples a
//! curve. Device-facing encoding belongs to `render::line::curve`.

use std::fmt;

use super::{LineStyle, ModelError, Revision};

/// Stable identity assigned by the owning session, which must ensure
/// uniqueness.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PathId(u64);

impl PathId {
    /// Wrap a session-assigned identifier. All `u64` values are valid.
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    /// Return the session-assigned integer.
    pub const fn value(self) -> u64 {
        self.0
    }
}

/// One typed path command in data space.
///
/// A `MoveTo` starts a new subpath. `LineTo`, `QuadTo` and `CubicTo` end at
/// `to` and use the current point as their start. `ClosePath` turns the current
/// subpath into a closed one without contributing a vertex.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PathCommand {
    /// Start a new open subpath at this point.
    MoveTo([f64; 2]),
    /// Straight segment to this point.
    LineTo([f64; 2]),
    /// Quadratic Bezier with one control point and one endpoint.
    QuadTo {
        /// Quadratic control point.
        control: [f64; 2],
        /// Quadratic endpoint.
        to: [f64; 2],
    },
    /// Cubic Bezier with two control points and one endpoint.
    CubicTo {
        /// First cubic control point.
        control1: [f64; 2],
        /// Second cubic control point.
        control2: [f64; 2],
        /// Cubic endpoint.
        to: [f64; 2],
    },
    /// Matplotlib `CLOSEPOLY`, without the ignored vertex.
    ///
    /// The closing straight segment runs from the last distinct point of the
    /// current subpath back to its start. A following draw command starts a new
    /// subpath at that start point; consecutive `ClosePath` commands draw
    /// nothing. A subpath with fewer than three distinct points is stroked as an
    /// open path, matching Agg's `vcgen_stroke` closed-vertex rule.
    ClosePath,
}

impl PathCommand {
    /// Return the endpoint of a draw command or the point of a `MoveTo`.
    ///
    /// `ClosePath` contributes no vertex, matching `Path.CLOSEPOLY`, so it has
    /// no endpoint of its own; the seam runs back to the subpath start.
    pub fn endpoint(self) -> Option<[f64; 2]> {
        match self {
            Self::MoveTo(point) | Self::LineTo(point) => Some(point),
            Self::QuadTo { to, .. } | Self::CubicTo { to, .. } => Some(to),
            Self::ClosePath => None,
        }
    }

    /// Whether this command draws a segment.
    pub fn is_draw(self) -> bool {
        matches!(
            self,
            Self::LineTo(_) | Self::QuadTo { .. } | Self::CubicTo { .. }
        )
    }

    /// Whether this command starts a new subpath.
    pub const fn is_move(self) -> bool {
        matches!(self, Self::MoveTo(_))
    }

    /// Whether this command closes the current subpath.
    pub const fn is_close(self) -> bool {
        matches!(self, Self::ClosePath)
    }
}

/// Structural failures at the path input boundary.
#[derive(Debug, Clone, PartialEq)]
pub enum PathError {
    /// A nonempty path must begin with `MoveTo`, matching Matplotlib's
    /// `Path.__init__` and `iter_bezier` contract.
    FirstCommandNotMoveTo,
    /// One command coordinate is NaN or infinite.
    NonFiniteCoordinate {
        /// Zero-based command index.
        command: usize,
        /// Stable point name inside the command.
        point: &'static str,
    },
    /// The committed style failed `LineStyle` validation.
    Style(ModelError),
    /// The caller based an update on an obsolete revision.
    RevisionConflict {
        /// Revision supplied by the caller.
        expected: Revision,
        /// Current committed revision.
        actual: Revision,
    },
    /// The monotonic commit counter cannot advance without wrapping.
    RevisionExhausted,
}

impl fmt::Display for PathError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::FirstCommandNotMoveTo => {
                write!(f, "path must start with MoveTo, matching Matplotlib Path")
            }
            Self::NonFiniteCoordinate { command, point } => {
                write!(f, "path command {command} has non-finite {point}")
            }
            Self::Style(error) => write!(f, "path style: {error}"),
            Self::RevisionConflict { expected, actual } => write!(
                f,
                "path revision conflict: expected {}, actual {}",
                expected.value(),
                actual.value()
            ),
            Self::RevisionExhausted => write!(f, "path commit revision exhausted"),
        }
    }
}

impl std::error::Error for PathError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Style(error) => Some(error),
            _ => None,
        }
    }
}

/// Owned command list for one path, including closed subpaths.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct PathData {
    commands: Vec<PathCommand>,
}

impl PathData {
    /// Validate and take ownership of a command list.
    ///
    /// Empty input is accepted and produces no stroke. A nonempty list must
    /// start with `MoveTo`; every coordinate must be finite. `ClosePath` may
    /// appear anywhere after the first `MoveTo` and never carries a vertex.
    pub fn new(commands: Vec<PathCommand>) -> Result<Self, PathError> {
        let data = Self { commands };
        data.validate()?;
        Ok(data)
    }

    fn validate(&self) -> Result<(), PathError> {
        if let Some(first) = self.commands.first()
            && !matches!(first, PathCommand::MoveTo(_))
        {
            return Err(PathError::FirstCommandNotMoveTo);
        }
        for (index, command) in self.commands.iter().enumerate() {
            match *command {
                PathCommand::MoveTo(to) | PathCommand::LineTo(to) => {
                    validate_point(index, "to", to)?;
                }
                PathCommand::QuadTo { control, to } => {
                    validate_point(index, "control", control)?;
                    validate_point(index, "to", to)?;
                }
                PathCommand::CubicTo {
                    control1,
                    control2,
                    to,
                } => {
                    validate_point(index, "control1", control1)?;
                    validate_point(index, "control2", control2)?;
                    validate_point(index, "to", to)?;
                }
                PathCommand::ClosePath => {}
            }
        }
        Ok(())
    }

    /// Borrow the committed command list.
    pub fn commands(&self) -> &[PathCommand] {
        &self.commands
    }

    /// Return the command count.
    pub fn len(&self) -> usize {
        self.commands.len()
    }

    /// Whether the path has no commands.
    pub fn is_empty(&self) -> bool {
        self.commands.is_empty()
    }

    /// Number of draw commands (`LineTo`, `QuadTo`, `CubicTo`).
    ///
    /// This is an O(number of commands) scan used by preparation and resource
    /// planning. It never evaluates a curve.
    pub fn draw_command_count(&self) -> usize {
        self.commands
            .iter()
            .filter(|command| command.is_draw())
            .count()
    }
}

fn validate_point(index: usize, point: &'static str, value: [f64; 2]) -> Result<(), PathError> {
    if value.iter().all(|component| component.is_finite()) {
        Ok(())
    } else {
        Err(PathError::NonFiniteCoordinate {
            command: index,
            point,
        })
    }
}

/// Commit stamps for one path. Values describe inputs, not cached geometry.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct PathRevisions {
    /// Latest committed transaction.
    pub commit: Revision,
    /// Latest commit that replaced commands.
    pub data: Revision,
    /// Latest commit that changed style values.
    pub style: Revision,
}

/// Consumed optimistic transaction against one path.
#[derive(Debug)]
pub struct PathUpdate {
    expected: Revision,
    data: Option<PathData>,
    style: Option<LineStyle>,
}

impl PathUpdate {
    /// Begin an update based on the observed commit revision.
    pub fn new(expected: Revision) -> Self {
        Self {
            expected,
            data: None,
            style: None,
        }
    }

    /// Replace the complete command list.
    pub fn with_data(mut self, data: PathData) -> Self {
        self.data = Some(data);
        self
    }

    /// Replace the complete stroke style.
    pub fn with_style(mut self, style: LineStyle) -> Self {
        self.style = Some(style);
        self
    }
}

/// Authoritative path input. Reads observe the latest successful commit.
#[derive(Debug)]
pub struct Path2D {
    id: PathId,
    data: PathData,
    style: LineStyle,
    revisions: PathRevisions,
}

impl Path2D {
    /// Commit initial owned commands and style at revision zero.
    pub fn new(id: PathId, data: PathData, style: LineStyle) -> Result<Self, PathError> {
        style_validate(style)?;
        Ok(Self {
            id,
            data,
            style,
            revisions: PathRevisions::default(),
        })
    }

    /// Return the session-assigned identity.
    pub fn id(&self) -> PathId {
        self.id
    }

    /// Borrow the committed command list.
    pub fn data(&self) -> &PathData {
        &self.data
    }

    /// Read the committed stroke style.
    pub fn style(&self) -> LineStyle {
        self.style
    }

    /// Read the committed revisions.
    pub fn revisions(&self) -> PathRevisions {
        self.revisions
    }

    /// Apply one optimistic update. A rejected update is consumed.
    ///
    /// An empty update preserves all committed revisions after the stale-caller
    /// check, matching the `Line2D` contract.
    pub fn commit(&mut self, update: PathUpdate) -> Result<PathRevisions, PathError> {
        if update.expected != self.revisions.commit {
            return Err(PathError::RevisionConflict {
                expected: update.expected,
                actual: self.revisions.commit,
            });
        }
        if let Some(style) = update.style {
            style_validate(style)?;
        }
        let data_changed = update.data.is_some();
        let style_changed = update.style.is_some_and(|style| style != self.style);
        if !data_changed && !style_changed {
            return Ok(self.revisions);
        }
        let next = self
            .revisions
            .commit
            .value()
            .checked_add(1)
            .ok_or(PathError::RevisionExhausted)?;
        let next = Revision::from_committed(next);
        if let Some(data) = update.data {
            self.data = data;
            self.revisions.data = next;
        }
        if style_changed && let Some(style) = update.style {
            self.style = style;
            self.revisions.style = next;
        }
        self.revisions.commit = next;
        Ok(self.revisions)
    }
}

fn style_validate(style: LineStyle) -> Result<(), PathError> {
    if !style.width_points.is_finite() || style.width_points < 0.0 {
        return Err(PathError::Style(ModelError::InvalidWidth {
            value: style.width_points,
        }));
    }
    for (channel, value) in style.color.into_iter().enumerate() {
        if !value.is_finite() || !(0.0..=1.0).contains(&value) {
            return Err(PathError::Style(ModelError::InvalidColorChannel {
                channel,
                value,
            }));
        }
    }
    Ok(())
}
