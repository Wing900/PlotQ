//! Curve limits, tolerance and upload-record contracts.
use super::super::LineError;

/// Default screen-space chord tolerance in physical pixels.
///
/// Agg's `conv_curve` uses `0.5 / approximation_scale`, i.e. 0.5 px with the
/// default scale, through `agg_curves.cpp::curve4_div`. This renderer defaults
/// to 0.25 px to leave headroom for MSAA coverage and the f32 anchor encoding.
/// The value is a hard error bound, not a visual target.
pub const DEFAULT_CURVE_TOLERANCE_PX: f64 = 0.25;

/// Agg's default screen-space chord tolerance in physical pixels.
pub const AGG_CURVE_TOLERANCE_PX: f64 = 0.5;

/// Default maximum command count in one path.
pub const DEFAULT_MAX_CURVE_COMMANDS: usize = 65_535;

/// Default maximum generated point count in one path.
pub const DEFAULT_MAX_CURVE_POINTS: u32 = 1_048_576;

/// Default maximum planned leaf count for one command.
pub const DEFAULT_MAX_SEGMENTS_PER_CURVE: u32 = 4_096;

/// Default maximum binary subdivision depth.
pub const DEFAULT_MAX_SUBDIVISION_DEPTH: u32 = 16;

/// Maximum binary subdivision depth accepted by the WGSL stack.
pub const MAX_SUBDIVISION_DEPTH: u32 = 20;

/// Screen-space flattening tolerance.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CurveTolerance {
    max_error_px: f64,
}

impl CurveTolerance {
    /// Validate a finite, strictly positive pixel tolerance.
    pub fn new(max_error_px: f64) -> Result<Self, LineError> {
        if !max_error_px.is_finite() || max_error_px <= 0.0 {
            return Err(LineError::InvalidConfiguration {
                name: "curve tolerance",
            });
        }
        Ok(Self { max_error_px })
    }

    /// Return the tolerance in physical pixels.
    pub const fn max_error_px(self) -> f64 {
        self.max_error_px
    }

    /// Agg-compatible 0.5 px tolerance for parity experiments.
    pub fn agg_parity() -> Self {
        Self {
            max_error_px: AGG_CURVE_TOLERANCE_PX,
        }
    }
}

impl Default for CurveTolerance {
    fn default() -> Self {
        Self {
            max_error_px: DEFAULT_CURVE_TOLERANCE_PX,
        }
    }
}

/// Logical and device-facing limits for one curve path.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CurveLimits {
    /// Maximum command count, including `MoveTo`.
    pub max_commands: usize,
    /// Maximum generated point count after expansion.
    pub max_points: u32,
    /// Maximum planned leaves for one command.
    pub max_segments_per_curve: u32,
    /// Maximum binary subdivision depth; at most [`MAX_SUBDIVISION_DEPTH`].
    pub max_subdivision_depth: u32,
    /// Maximum f32 anchor/local encoding error in display pixels.
    pub max_error_px: f64,
}

impl Default for CurveLimits {
    fn default() -> Self {
        Self {
            max_commands: DEFAULT_MAX_CURVE_COMMANDS,
            max_points: DEFAULT_MAX_CURVE_POINTS,
            max_segments_per_curve: DEFAULT_MAX_SEGMENTS_PER_CURVE,
            max_subdivision_depth: DEFAULT_MAX_SUBDIVISION_DEPTH,
            max_error_px: 0.01,
        }
    }
}

impl CurveLimits {
    pub(super) fn validate(self) -> Result<Self, LineError> {
        if self.max_commands == 0 || self.max_commands > u32::MAX as usize {
            return Err(LineError::InvalidConfiguration {
                name: "curve max_commands",
            });
        }
        if self.max_points == 0 {
            return Err(LineError::InvalidConfiguration {
                name: "curve max_points",
            });
        }
        if self.max_segments_per_curve == 0 || self.max_segments_per_curve > (1u32 << 20) {
            return Err(LineError::InvalidConfiguration {
                name: "curve max_segments_per_curve",
            });
        }
        if self.max_subdivision_depth == 0 || self.max_subdivision_depth > MAX_SUBDIVISION_DEPTH {
            return Err(LineError::InvalidConfiguration {
                name: "curve max_subdivision_depth",
            });
        }
        if !self.max_error_px.is_finite() || self.max_error_px <= 0.0 {
            return Err(LineError::InvalidConfiguration {
                name: "curve max_error_px",
            });
        }
        Ok(self)
    }
}

/// One GPU command record. The byte layout is 40 bytes, matching `Cmd` in
/// `flatten.wgsl`: four `vec2<f32>` followed by `run_id` and `flags`.
#[derive(Debug, Clone, Copy, PartialEq)]
#[repr(C)]
pub struct CurveCommand {
    /// Start point.
    pub p0: [f32; 2],
    /// First cubic control point; equal to `p0` for a line.
    pub p1: [f32; 2],
    /// Second cubic control point; equal to `p3` for a line.
    pub p2: [f32; 2],
    /// End point.
    pub p3: [f32; 2],
    /// Zero-based run identifier.
    pub run_id: u32,
    /// Bit 0: first command in its run. Bit 1: straight line. Bit 2: the run is
    /// a closed subpath.
    pub flags: u32,
}

impl CurveCommand {
    /// First command in its run; its output includes the run start point.
    pub const FIRST: u32 = 1;
    /// Straight line command; no curve recursion.
    pub const LINE: u32 = 2;
    /// The run is a closed subpath. The flatten pass copies this bit into the
    /// generated run id so the stroke shader can suppress end caps at the seam.
    pub const CLOSED_RUN: u32 = 4;

    /// Whether the command starts its run.
    pub const fn is_first(self) -> bool {
        self.flags & Self::FIRST != 0
    }

    /// Whether the command is a straight line.
    pub const fn is_line(self) -> bool {
        self.flags & Self::LINE != 0
    }

    /// Whether the command belongs to a closed run.
    pub const fn is_closed_run(self) -> bool {
        self.flags & Self::CLOSED_RUN != 0
    }
}
