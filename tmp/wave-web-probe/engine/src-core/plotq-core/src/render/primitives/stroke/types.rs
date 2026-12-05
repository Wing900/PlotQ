//! Public line styles, capabilities and draw requests.
use super::{CurveLimits, CurveTolerance, LineDash, LineError, LineView};
use crate::model::{Line2D, Path2D};

/// Support state for one GPU line capability.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineSupport {
    /// Implemented and covered by this revision's interface.
    Implemented,
    /// The interface exists, but the GPU drawing path is not implemented.
    NotImplemented,
    /// Outside the first-version scope and rejected explicitly.
    Unsupported,
}

/// End-cap choices. Butt, Square and Round are implemented.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LineCap {
    /// Stop at the endpoint.
    Butt,
    /// Extend half the stroke width beyond the endpoint along the segment.
    Square,
    /// Add a circular endpoint.
    Round,
}

/// Corner-join choices. Miter, Bevel and Round are implemented.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LineJoin {
    /// Intersect outer edges, limited by the miter limit.
    Miter,
    /// Connect outer edges with a bevel.
    Bevel,
    /// Join with a circular arc.
    Round,
}

/// Capability matrix for this revision of the GPU line route.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineCapabilities {
    /// CPU finite-run segmentation and f64-anchor/f32-local encoding.
    pub cpu_finite_runs_and_anchor_encoding: LineSupport,
    /// GPU pipeline creation and command encoding.
    pub gpu_draw_pipeline: LineSupport,
    /// GPU vertex expansion implemented in `line.wgsl`.
    pub gpu_wgsl_expansion: LineSupport,
    /// 2D linear-axis line rendering through the GPU route.
    pub linear_axes_2d: LineSupport,
    /// Opaque single-color line rendering.
    pub opaque_color: LineSupport,
    /// Butt end caps.
    pub butt_cap: LineSupport,
    /// Square (Matplotlib `projecting`) end caps.
    pub square_cap: LineSupport,
    /// Miter joins with a finite limit.
    pub miter_join: LineSupport,
    /// Bevel joins.
    pub bevel_join: LineSupport,
    /// 4x multisample antialiasing through the outer target.
    pub msaa_4x: LineSupport,
    /// Dash pattern and offset with GPU phase scan.
    pub dash_pattern: LineSupport,
    /// Dash-specific Butt end caps.
    pub dash_butt_cap: LineSupport,
    /// Dash-specific Square end caps.
    pub dash_square_cap: LineSupport,
    /// Dash-specific Round end caps.
    pub dash_round_cap: LineSupport,
    /// Explicit dash offset support.
    pub dash_offset: LineSupport,
    /// Per-run GPU phase scan without CPU point traversal.
    pub dash_gpu_phase_scan: LineSupport,
    /// Non-opaque colors or blended coverage.
    pub transparency: LineSupport,
    /// Round end caps.
    pub round_cap: LineSupport,
    /// Round joins.
    pub round_join: LineSupport,
    /// Quadratic Bezier input through `Path2D`.
    pub curve_quadratic: LineSupport,
    /// Cubic Bezier input through `Path2D`.
    pub curve_cubic: LineSupport,
    /// Multiple open subpaths in one `Path2D`.
    pub curve_multi_subpath: LineSupport,
    /// GPU screen-space flattening of `Path2D` controls.
    pub curve_gpu_flattening: LineSupport,
    /// Dash patterns combined with curves.
    pub curve_dash: LineSupport,
    /// Closed subpaths through `Path2D` (`CLOSEPOLY`); fills stay unsupported.
    pub curve_closed_path: LineSupport,
    /// Automatic CPU tessellation fallback.
    pub cpu_geometry_fallback: LineSupport,
}

impl LineCapabilities {
    /// State of this module in the current revision.
    pub const CURRENT: Self = Self {
        cpu_finite_runs_and_anchor_encoding: LineSupport::Implemented,
        gpu_draw_pipeline: LineSupport::Implemented,
        gpu_wgsl_expansion: LineSupport::Implemented,
        linear_axes_2d: LineSupport::Implemented,
        opaque_color: LineSupport::Implemented,
        butt_cap: LineSupport::Implemented,
        square_cap: LineSupport::Implemented,
        miter_join: LineSupport::Implemented,
        bevel_join: LineSupport::Implemented,
        msaa_4x: LineSupport::Implemented,
        dash_pattern: LineSupport::Implemented,
        dash_butt_cap: LineSupport::Implemented,
        dash_square_cap: LineSupport::Implemented,
        dash_round_cap: LineSupport::Implemented,
        dash_offset: LineSupport::Implemented,
        dash_gpu_phase_scan: LineSupport::Implemented,
        transparency: LineSupport::Unsupported,
        round_cap: LineSupport::Implemented,
        round_join: LineSupport::Implemented,
        curve_quadratic: LineSupport::Implemented,
        curve_cubic: LineSupport::Implemented,
        curve_multi_subpath: LineSupport::Implemented,
        curve_gpu_flattening: LineSupport::Implemented,
        curve_dash: LineSupport::Unsupported,
        curve_closed_path: LineSupport::Implemented,
        cpu_geometry_fallback: LineSupport::Unsupported,
    };
}

/// First-version appearance choices supplied by the caller.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LineAppearance {
    /// End-cap rule.
    pub cap: LineCap,
    /// Join rule.
    pub join: LineJoin,
    /// Finite miter ratio, at least 1.
    pub miter_limit: f32,
}

impl Default for LineAppearance {
    fn default() -> Self {
        Self {
            cap: LineCap::Butt,
            join: LineJoin::Miter,
            miter_limit: 4.0,
        }
    }
}

impl LineAppearance {
    /// Reject choices outside the current scope with a typed error.
    ///
    /// Butt, Square and Round caps are accepted. Miter, Bevel and Round joins
    /// are accepted. The miter limit stays validated even when the selected
    /// join does not consume it.
    pub fn validate(self) -> Result<(), LineError> {
        if !self.miter_limit.is_finite() || self.miter_limit < 1.0 {
            return Err(LineError::InvalidConfiguration {
                name: "miter_limit",
            });
        }
        Ok(())
    }
}

/// One curve-path draw request. The caller owns the path, view and style.
#[derive(Debug, Clone, Copy)]
pub struct CurveRenderRequest<'a> {
    /// Authoritative f64 path input.
    pub path: &'a Path2D,
    /// f64 view parameters; independent of the data revision.
    pub view: LineView,
    /// Cap/join choices for this path.
    pub appearance: LineAppearance,
    /// Screen-space chord tolerance for the GPU expansion.
    pub tolerance: CurveTolerance,
    /// Logical and device-facing expansion limits.
    pub limits: CurveLimits,
    /// Dash patterns are rejected for curves instead of falling back to solid.
    pub dash: Option<LineDash>,
}

/// One line draw request. The caller owns the line, view and style values.
#[derive(Debug, Clone, Copy)]
pub struct LineRenderRequest<'a> {
    /// Authoritative f64 line input.
    pub line: &'a Line2D,
    /// f64 view parameters; independent of the data revision.
    pub view: LineView,
    /// Cap/join choices for this line.
    pub appearance: LineAppearance,
    /// Optional dash pattern, offset and dash-specific cap/join choices.
    pub dash: Option<LineDash>,
}
