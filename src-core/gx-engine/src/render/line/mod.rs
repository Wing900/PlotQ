//! GPU polyline route: CPU preparation, resident buffers and static WGSL draw.
//!
//! The route covers 2D linear or reversed axes, opaque colors, Butt/Round caps,
//! Miter/Bevel/Round joins, explicit miter-limit fallback and the outer target's
//! MSAA. It never owns a window, device or queue. The outer renderer creates the
//! render pass, performs the single frame clear and owns the MSAA resolve; this
//! module only encodes into that existing pass.
//!
//! Data revisions re-scan finite runs, fold adjacent duplicates, encode f64
//! anchors and f32 local points, and upload only then. View/style/target changes
//! write the 64-byte uniform without walking or re-uploading points. Round caps
//! and joins add a triangle-list disc pass; points and run ids remain resident.

mod pipeline;
mod prepare;
mod resources;
mod round_geometry;

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::ops::Range;

use crate::model::{Line2D, LineId};
use crate::solve::TransformError;

pub use pipeline::{LineDrawStats, LineFramePlan, LineTargetInfo};
pub use prepare::{
    LinePrecision, LinePreparer, LineView, PrepareLimits, PrepareOutcome, PreparedLine,
};
pub use resources::LineResourcePlan;

use pipeline::LinePipelines;
use resources::{LineResources, LineUpdateInput};
use round_geometry::{cap_vertex_range, join_vertex_range};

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

/// End-cap choices. Butt and Round are implemented; Square is rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LineCap {
    /// Stop at the endpoint.
    Butt,
    /// Extend half the stroke width beyond the endpoint.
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
    /// Miter joins with a finite limit.
    pub miter_join: LineSupport,
    /// Bevel joins.
    pub bevel_join: LineSupport,
    /// 4x multisample antialiasing through the outer target.
    pub msaa_4x: LineSupport,
    /// Dashed lines.
    pub dash: LineSupport,
    /// Non-opaque colors or blended coverage.
    pub transparency: LineSupport,
    /// Round end caps.
    pub round_cap: LineSupport,
    /// Round joins.
    pub round_join: LineSupport,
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
        miter_join: LineSupport::Implemented,
        bevel_join: LineSupport::Implemented,
        msaa_4x: LineSupport::Implemented,
        dash: LineSupport::Unsupported,
        transparency: LineSupport::Unsupported,
        round_cap: LineSupport::Implemented,
        round_join: LineSupport::Implemented,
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
    /// Butt and Round caps are accepted; Square remains unsupported. Miter,
    /// Bevel and Round joins are accepted. The miter limit stays validated even
    /// when the selected join does not consume it.
    pub fn validate(self) -> Result<(), LineError> {
        if !self.miter_limit.is_finite() || self.miter_limit < 1.0 {
            return Err(LineError::InvalidConfiguration {
                name: "miter_limit",
            });
        }
        if self.cap == LineCap::Square {
            return Err(LineError::Unsupported {
                feature: "square cap",
            });
        }
        Ok(())
    }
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
}

/// Typed failures from the GPU line route.
#[derive(Debug)]
pub enum LineError {
    /// A requested capability is outside the first-version scope.
    Unsupported {
        /// Stable capability name used in diagnostics.
        feature: &'static str,
    },
    /// The first version supports opaque colors only.
    UnsupportedTransparency,
    /// A configuration value is outside its documented domain.
    InvalidConfiguration {
        /// Stable parameter name used in diagnostics.
        name: &'static str,
    },
    /// The prepared target and pipeline sample counts do not match.
    TargetMismatch {
        /// Pipeline sample count.
        expected: u32,
        /// Actual target sample count.
        actual: u32,
    },
    /// Anchor/local encoding cannot meet the declared pixel error budget.
    PrecisionBudgetExceeded {
        /// Estimated component error in display pixels.
        error_px: f64,
        /// Configured maximum error in display pixels.
        budget_px: f64,
    },
    /// A logical count or byte budget would be exceeded.
    LimitExceeded {
        /// Resource or logical array name.
        resource: &'static str,
        /// Required value.
        required: u64,
        /// Configured or device limit.
        limit: u64,
    },
    /// A fallible CPU allocation at the GX boundary failed.
    AllocationFailed,
    /// A frame plan was overtaken by a later prepare call.
    StaleFramePlan {
        /// Frame id carried by the plan.
        prepared: u64,
        /// Current renderer frame id.
        current: u64,
    },
    /// Shader or render-pipeline validation failed.
    Pipeline(String),
    /// The f64 data-to-display transform rejected the view or a point.
    Transform(TransformError),
}

impl fmt::Display for LineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported { feature } => {
                write!(
                    f,
                    "GPU line feature is unsupported in this version: {feature}"
                )
            }
            Self::UnsupportedTransparency => write!(
                f,
                "GPU line first version supports opaque color only (alpha = 1)"
            ),
            Self::InvalidConfiguration { name } => {
                write!(f, "invalid GPU line configuration: {name}")
            }
            Self::TargetMismatch { expected, actual } => write!(
                f,
                "GPU line sample count mismatch: pipeline {expected}, target {actual}"
            ),
            Self::PrecisionBudgetExceeded {
                error_px,
                budget_px,
            } => write!(
                f,
                "GPU line precision budget exceeded: estimated {error_px} px > {budget_px} px"
            ),
            Self::LimitExceeded {
                resource,
                required,
                limit,
            } => write!(
                f,
                "GPU line {resource} limit exceeded: required {required}, limit {limit}"
            ),
            Self::AllocationFailed => write!(f, "GPU line CPU allocation failed"),
            Self::StaleFramePlan { prepared, current } => write!(
                f,
                "GPU line frame plan is stale: prepared frame {prepared}, current frame {current}"
            ),
            Self::Pipeline(message) => write!(f, "GPU line pipeline validation failed: {message}"),
            Self::Transform(error) => write!(f, "GPU line view transform: {error}"),
        }
    }
}

impl std::error::Error for LineError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Transform(error) => Some(error),
            _ => None,
        }
    }
}

impl From<TransformError> for LineError {
    fn from(error: TransformError) -> Self {
        Self::Transform(error)
    }
}

/// Stateful line entry point. It owns pipelines and per-line resident resources,
/// never a window, device or queue.
///
/// Resident resources are keyed by the model's stable `LineId`. Reusing one ID
/// for a different line object requires `remove_line` first.
pub struct LineRenderer {
    pipelines: LinePipelines,
    sample_count: u32,
    frame_id: u64,
    lines: HashMap<LineId, LineResources>,
}

impl LineRenderer {
    /// Create pipelines for one target format and sample count.
    ///
    /// Validation errors from WGSL or pipeline creation are captured and
    /// returned as [`LineError::Pipeline`].
    pub fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        sample_count: u32,
    ) -> Result<Self, LineError> {
        if sample_count != 1 && sample_count != 4 {
            return Err(LineError::Unsupported {
                feature: "sample count other than 1 or 4",
            });
        }
        Ok(Self {
            pipelines: pipeline::create_pipelines(device, format, sample_count)?,
            sample_count,
            frame_id: 0,
            lines: HashMap::new(),
        })
    }

    /// Return the explicit capability matrix for this revision.
    pub const fn capabilities() -> LineCapabilities {
        LineCapabilities::CURRENT
    }

    /// Prepare all line requests and queue their point/uniform writes.
    ///
    /// This must run before the outer render pass begins. It does not clear,
    /// begin a pass, submit or present. Data revisions upload points; view,
    /// style and target-size changes upload only the uniform. Duplicate
    /// `LineId` values in one frame are rejected because the uniform is
    /// per-line, not per-draw. Each successful call advances the plan
    /// generation; older plans become stale.
    pub fn prepare_frame(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target: LineTargetInfo,
        requests: &[LineRenderRequest<'_>],
    ) -> Result<LineFramePlan, LineError> {
        if target.width == 0 || target.height == 0 {
            return Err(LineError::InvalidConfiguration {
                name: "target size",
            });
        }
        if target.sample_count != self.sample_count {
            return Err(LineError::TargetMismatch {
                expected: self.sample_count,
                actual: target.sample_count,
            });
        }
        let mut seen = HashSet::new();
        for request in requests {
            if !seen.insert(request.line.id()) {
                return Err(LineError::InvalidConfiguration {
                    name: "duplicate line id",
                });
            }
        }
        let frame_id = self
            .frame_id
            .checked_add(1)
            .ok_or(LineError::LimitExceeded {
                resource: "frame id",
                required: u64::MAX,
                limit: u64::MAX,
            })?;
        self.frame_id = frame_id;
        let mut plan = LineFramePlan::new(frame_id);
        for request in requests {
            self.prepare_request(device, queue, target, request, &mut plan)?;
        }
        Ok(plan)
    }

    fn prepare_request(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target: LineTargetInfo,
        request: &LineRenderRequest<'_>,
        plan: &mut LineFramePlan,
    ) -> Result<(), LineError> {
        let line = request.line;
        request.appearance.validate()?;
        let style = line.style();
        if !style.visible || style.width_points == 0.0 {
            return Ok(());
        }
        if style.color[3] != 1.0 {
            return Err(LineError::UnsupportedTransparency);
        }
        let width_px = request.view.width_px(style.width_points)?;
        if width_px == 0.0 {
            return Ok(());
        }
        let id = line.id();
        if !self.lines.contains_key(&id) {
            self.lines
                .insert(id, LineResources::new(&self.pipelines.bind_group_layout));
        }
        let resources = self
            .lines
            .get_mut(&id)
            .ok_or(LineError::InvalidConfiguration {
                name: "line resource",
            })?;
        let update = resources.update(
            device,
            queue,
            LineUpdateInput {
                line,
                view: &request.view,
                appearance: request.appearance,
                width_px,
                target,
            },
        )?;
        if update.runs.is_empty() || update.plan.point_count == 0 {
            return Ok(());
        }
        plan.push(id, update);
        Ok(())
    }

    /// Validate that a frame plan still belongs to the current generation.
    ///
    /// This is the same check used by [`Self::encode`] and is exposed for
    /// diagnostics and regression callers.
    pub fn validate_plan(&self, plan: &LineFramePlan) -> Result<(), LineError> {
        check_frame_id(plan.frame_id(), self.frame_id)
    }

    /// Encode all prepared line draws into an existing render pass.
    ///
    /// The pass is owned by the caller and already contains the frame's single
    /// clear. This method does not clear, resolve, submit or present. A plan
    /// prepared before a newer prepare call or resource removal returns
    /// [`LineError::StaleFramePlan`].
    pub fn encode(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        plan: &LineFramePlan,
    ) -> Result<(), LineError> {
        self.validate_plan(plan)?;
        for item in plan.items() {
            let resources = self
                .lines
                .get(&item.id)
                .ok_or(LineError::InvalidConfiguration {
                    name: "line resource",
                })?;
            let bind_group = resources
                .bind_group()
                .ok_or(LineError::InvalidConfiguration {
                    name: "line bind group",
                })?;
            pass.set_bind_group(0, bind_group, &[]);
            pass.set_pipeline(&self.pipelines.segment);
            for run in &item.runs {
                pass.draw(vertex_range(run.start, run.end)?, 0..1);
            }
            if item.join != LineJoin::Round {
                pass.set_pipeline(&self.pipelines.join);
                for run in &item.runs {
                    pass.draw(vertex_range(run.start, run.end)?, 0..1);
                }
            }
            if item.cap == LineCap::Round || item.join == LineJoin::Round {
                let ranges = round_pass_ranges(&item.runs, item.cap, item.join, item.arc_segments)?;
                if item.cap == LineCap::Round && !ranges.caps.is_empty() {
                    pass.set_pipeline(&self.pipelines.disc_cap);
                    for range in ranges.caps {
                        pass.draw(range, 0..1);
                    }
                }
                if item.join == LineJoin::Round && !ranges.joins.is_empty() {
                    pass.set_pipeline(&self.pipelines.disc_join);
                    for range in ranges.joins {
                        pass.draw(range, 0..1);
                    }
                }
            }
        }
        Ok(())
    }

    /// Drop resident resources for one line. Returns whether an entry existed.
    pub fn remove_line(&mut self, id: LineId) -> bool {
        let removed = self.lines.remove(&id).is_some();
        if removed {
            self.frame_id = self.frame_id.wrapping_add(1);
        }
        removed
    }

    /// Drop all resident line resources.
    pub fn clear(&mut self) {
        self.lines.clear();
        self.frame_id = self.frame_id.wrapping_add(1);
    }

    /// Number of lines with resident CPU/GPU state.
    pub fn resident_line_count(&self) -> usize {
        self.lines.len()
    }
}

fn check_frame_id(prepared: u64, current: u64) -> Result<(), LineError> {
    if prepared == current {
        Ok(())
    } else {
        Err(LineError::StaleFramePlan { prepared, current })
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
struct RoundPassRanges {
    caps: Vec<Range<u32>>,
    joins: Vec<Range<u32>>,
}

/// Build the exact virtual vertex ranges submitted by the Round passes.
///
/// Cap and join use different strides. This function is shared by `encode`
/// and the regression tests so the submitted range and the resource statistics
/// cannot drift apart again.
fn round_pass_ranges(
    runs: &[Range<u32>],
    cap: LineCap,
    join: LineJoin,
    arc_segments: u32,
) -> Result<RoundPassRanges, LineError> {
    let mut ranges = RoundPassRanges::default();
    if cap == LineCap::Round {
        for run in runs {
            if run.end - run.start < 2 {
                continue;
            }
            ranges.caps.push(cap_vertex_range(run.start, arc_segments)?);
            ranges
                .caps
                .push(cap_vertex_range(run.end - 1, arc_segments)?);
        }
    }
    if join == LineJoin::Round {
        for run in runs {
            if run.end - run.start < 3 {
                continue;
            }
            ranges
                .joins
                .push(join_vertex_range(run.start + 1, run.end - 1, arc_segments)?);
        }
    }
    Ok(ranges)
}

fn vertex_range(start: u32, end: u32) -> Result<Range<u32>, LineError> {
    scaled_vertex_range(start, end, 6, "vertices")
}

fn scaled_vertex_range(
    start: u32,
    end: u32,
    stride: u32,
    resource: &'static str,
) -> Result<Range<u32>, LineError> {
    if end <= start || stride == 0 {
        return Err(LineError::InvalidConfiguration { name: "run range" });
    }
    let start = start.checked_mul(stride).ok_or(LineError::LimitExceeded {
        resource,
        required: u64::from(start) * u64::from(stride),
        limit: u64::from(u32::MAX),
    })?;
    let end = end.checked_mul(stride).ok_or(LineError::LimitExceeded {
        resource,
        required: u64::from(end) * u64::from(stride),
        limit: u64::from(u32::MAX),
    })?;
    Ok(start..end)
}

#[cfg(test)]
mod tests {
    use super::{
        LineAppearance, LineCap, LineError, LineJoin, LinePreparer, LineResourcePlan, LineView,
        check_frame_id, round_pass_ranges,
    };
    use crate::model::{Line2D, LineData, LineId, LineStyle};
    use std::ops::Range;

    type RangeFixture = (Vec<Range<u32>>, super::RoundPassRanges, LineResourcePlan);

    fn line(points: Vec<[f64; 2]>) -> Result<Line2D, Box<dyn std::error::Error>> {
        Ok(Line2D::new(
            LineId::new(1),
            LineData::from_points(points),
            LineStyle::default(),
        )?)
    }

    fn view() -> Result<LineView, Box<dyn std::error::Error>> {
        Ok(LineView::from_ranges(
            [0.0, 10.0],
            [0.0, 10.0],
            [800.0, 600.0],
            100.0,
        )?)
    }

    fn ranges_for(
        points: Vec<[f64; 2]>,
        cap: LineCap,
        join: LineJoin,
        arc_segments: u32,
    ) -> Result<RangeFixture, Box<dyn std::error::Error>> {
        let line = line(points)?;
        let mut preparer = LinePreparer::default();
        let outcome = preparer.prepare(&line, &view()?)?;
        let runs = outcome.prepared.runs().to_vec();
        let plan = LineResourcePlan::from_prepared_with(
            outcome.prepared,
            LineAppearance {
                cap,
                join,
                miter_limit: 4.0,
            },
            arc_segments,
        )?;
        let ranges = round_pass_ranges(&runs, cap, join, arc_segments)?;
        Ok((runs, ranges, plan))
    }

    #[test]
    fn stale_frame_plan_is_rejected() {
        assert!(matches!(
            check_frame_id(1, 2),
            Err(LineError::StaleFramePlan {
                prepared: 1,
                current: 2
            })
        ));
        assert!(check_frame_id(2, 2).is_ok());
    }

    #[test]
    fn two_point_cap_ranges_use_cap_stride_and_do_not_leak()
    -> Result<(), Box<dyn std::error::Error>> {
        // The endpoints are deliberately different so a wrong node decode
        // cannot be hidden by symmetric coordinates.
        let (_, ranges, plan) = ranges_for(
            vec![[0.0, 0.0], [10.0, 5.0]],
            LineCap::Round,
            LineJoin::Round,
            8,
        )?;
        assert_eq!(ranges.caps, vec![0..24, 24..48]);
        assert!(ranges.joins.is_empty());
        assert_eq!(ranges.caps[0].end - ranges.caps[0].start, 24);
        assert_eq!(ranges.caps[1].end - ranges.caps[1].start, 24);
        assert_eq!(plan.disc_vertex_count, 48);
        assert_eq!(plan.disc_draw_calls, 2);
        assert_eq!(plan.draw_calls, 3);
        Ok(())
    }

    #[test]
    fn two_point_cap_ranges_scale_with_arc_segments() -> Result<(), Box<dyn std::error::Error>> {
        let (_, ranges, plan) = ranges_for(
            vec![[0.0, 0.0], [10.0, 5.0]],
            LineCap::Round,
            LineJoin::Miter,
            24,
        )?;
        assert_eq!(ranges.caps, vec![0..72, 72..144]);
        assert!(ranges.joins.is_empty());
        assert_eq!(plan.disc_vertex_count, 144);
        assert_eq!(plan.disc_draw_calls, 2);
        assert_eq!(plan.draw_calls, 4); // segment + join strip + two caps
        Ok(())
    }

    #[test]
    fn multi_run_cap_and_join_ranges_match_resource_stats() -> Result<(), Box<dyn std::error::Error>>
    {
        let points = vec![
            [0.0, 0.0],
            [1.0, 1.0],
            [f64::NAN, 0.0],
            [3.0, 3.0],
            [4.0, 4.0],
            [5.0, 3.0],
        ];
        let (runs, ranges, plan) = ranges_for(points, LineCap::Round, LineJoin::Round, 8)?;
        assert_eq!(runs, vec![0..2, 2..5]);
        // Caps are virtual spaces at node indices, so the second run starts
        // at node 2 and ends at node 4. The gap at node 3 is intentional.
        assert_eq!(ranges.caps, vec![0..24, 24..48, 48..72, 96..120]);
        // Only the three-point run has one interior join node (node 3).
        assert_eq!(ranges.joins, vec![45..60]);
        assert_eq!(plan.disc_vertex_count, 111);
        assert_eq!(plan.disc_draw_calls, 5);
        assert_eq!(plan.draw_calls, 7);

        let cap_vertices: u64 = ranges
            .caps
            .iter()
            .map(|range| u64::from(range.end - range.start))
            .sum();
        let join_vertices: u64 = ranges
            .joins
            .iter()
            .map(|range| u64::from(range.end - range.start))
            .sum();
        assert_eq!(cap_vertices + join_vertices, plan.disc_vertex_count);
        assert_eq!(
            ranges.caps.len() + ranges.joins.len(),
            plan.disc_draw_calls as usize
        );
        Ok(())
    }

    #[test]
    fn round_cap_with_butt_miter_bevel_and_round_join_keeps_ranges_consistent()
    -> Result<(), Box<dyn std::error::Error>> {
        let points = vec![[0.0, 0.0], [5.0, 5.0], [10.0, 0.0]];
        for join in [LineJoin::Miter, LineJoin::Bevel, LineJoin::Round] {
            let (_, ranges, plan) = ranges_for(points.clone(), LineCap::Round, join, 8)?;
            assert_eq!(ranges.caps, vec![0..24, 48..72]);
            if join == LineJoin::Round {
                assert_eq!(ranges.joins, vec![15..30]);
                assert_eq!(plan.disc_draw_calls, 3);
                assert_eq!(plan.draw_calls, 4);
            } else {
                assert!(ranges.joins.is_empty());
                assert_eq!(plan.disc_draw_calls, 2);
                assert_eq!(plan.draw_calls, 4);
            }
            let cap_vertices: u64 = ranges
                .caps
                .iter()
                .map(|range| u64::from(range.end - range.start))
                .sum();
            let join_vertices: u64 = ranges
                .joins
                .iter()
                .map(|range| u64::from(range.end - range.start))
                .sum();
            assert_eq!(cap_vertices + join_vertices, plan.disc_vertex_count);
        }
        Ok(())
    }

    #[test]
    fn butt_round_has_only_join_ranges() -> Result<(), Box<dyn std::error::Error>> {
        let (_, ranges, plan) = ranges_for(
            vec![[0.0, 0.0], [5.0, 5.0], [10.0, 0.0]],
            LineCap::Butt,
            LineJoin::Round,
            8,
        )?;
        assert!(ranges.caps.is_empty());
        assert_eq!(ranges.joins, vec![15..30]);
        assert_eq!(plan.disc_vertex_count, 15);
        assert_eq!(plan.disc_draw_calls, 1);
        assert_eq!(plan.draw_calls, 2);
        Ok(())
    }
}
