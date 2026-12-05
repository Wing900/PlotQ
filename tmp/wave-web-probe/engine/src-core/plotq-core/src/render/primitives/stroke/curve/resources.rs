//! Resident GPU state for one curve path.
//!
//! The module owns the compute pipelines that expand anchor-local cubic
//! controls into a screen-space polyline and the render-side bind groups that
//! feed the existing line strip, join and round-cap pipelines. Control points
//! and the generated polyline stay resident; a frame reuses the expansion
//! whenever the data revision, the signed axis scale, the tolerance and the
//! subdivision limits are unchanged, so pure panning re-uploads nothing.

use crate::model::{LineStyle, Path2D, PathId, Revision};
use crate::render::core::memory::upload::FrameUploads;

use super::super::pipeline::LinePipelines;
use super::super::prepare::LineView;
use super::super::resources::{
    LineUniformInput, LineUniforms, UNIFORM_BYTES, storage_buffer_limit,
};
use super::super::round_geometry::{arc_segments_for_half_width, join_vertex_stride};
use super::super::{LineAppearance, LineCap, LineError, LineJoin, LineTargetInfo};
use super::prepare::CurvePreparer;
use super::types::{CurveLimits, CurveTolerance};

use super::buffers::{CurveBuffers, create_buffers, ensure_buffers};
use super::encoding::{CurveParams, write_commands, write_local_points, write_u32s};
use super::pipeline::CurvePipelines;

/// Byte stride of one [`CurveCommand`] record.
pub(crate) const COMMAND_STRIDE_BYTES: u64 = 40;

/// Byte stride of one generated local point.
pub(crate) const GENERATED_POINT_STRIDE_BYTES: u64 = 8;

/// Byte stride of one generated run id.
pub(crate) const GENERATED_RUN_ID_STRIDE_BYTES: u64 = 4;

/// Byte size of one indirect draw record.
pub(crate) const INDIRECT_RECORD_BYTES: u64 = 16;

/// Number of indirect draw records: segment, join, and round caps, plus the
/// segment record repeated for the join disc pipeline.
pub(crate) const CURVE_ARGS_RECORDS: u64 = 4;

/// Byte size of the compute parameter block.
pub(crate) const CURVE_PARAMS_BYTES: u64 = 48;

/// Byte size of the status/total statistics block.
pub(crate) const CURVE_STATS_BYTES: u64 = 16;

/// Threads per flatten dispatch.
const COMMAND_WORKGROUP: u32 = 64;

/// Generation status reported by the compute passes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CurveStatus {
    /// Raw status word. Zero means the expansion honoured every limit.
    pub bits: u32,
    /// Exact generated point count reported by the scan pass.
    pub points: u32,
}

impl CurveStatus {
    /// A subdivision reached the configured depth limit.
    pub const DEPTH: u32 = 1;
    /// A command exceeded `max_segments_per_curve`.
    pub const LEAVES: u32 = 2;
    /// The scan total exceeded the resident point capacity.
    pub const CAPACITY: u32 = 4;

    /// Whether the expansion respected every limit.
    pub const fn is_clean(self) -> bool {
        self.bits == 0
    }
}

/// Inputs for one resident-path update.
pub(crate) struct CurveUpdateInput<'a> {
    pub(crate) path: &'a Path2D,
    pub(crate) view: &'a LineView,
    pub(crate) appearance: LineAppearance,
    pub(crate) tolerance: CurveTolerance,
    pub(crate) limits: CurveLimits,
    pub(crate) width_px: f32,
    pub(crate) target: LineTargetInfo,
}

/// CPU/GPU work reported by one path prepare call.
#[derive(Debug)]
pub(crate) struct CurveUpdate {
    pub(crate) id: PathId,
    pub(crate) appearance: LineAppearance,
    pub(crate) cap_count: u32,
    pub(crate) command_count: u32,
    pub(crate) point_capacity: u32,
    pub(crate) run_count: u32,
    pub(crate) command_upload_bytes: u64,
    pub(crate) bound_upload_bytes: u64,
    pub(crate) cap_upload_bytes: u64,
    pub(crate) uniform_upload_bytes: u64,
    pub(crate) buffer_creations: u32,
    pub(crate) scanned_commands: u64,
    pub(crate) expansion_encoded: bool,
}

impl CurveUpdate {
    pub(crate) fn is_empty(&self) -> bool {
        self.command_count == 0 || self.point_capacity == 0
    }
}

/// Which buffers a capacity growth had to replace.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct CurveRebuilt {
    pub(crate) commands: bool,
    pub(crate) counts: bool,
    pub(crate) points: bool,
    pub(crate) caps: bool,
}

impl CurveRebuilt {
    pub(super) fn any(self) -> bool {
        self.commands || self.counts || self.points || self.caps
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct ExpansionKey {
    data: Revision,
    scale: [f64; 2],
    tolerance_px: f64,
    max_depth: u32,
    max_leaves: u32,
    point_capacity: u32,
    join_stride: u32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct RenderKey {
    data: Revision,
    style: LineStyle,
    view: LineView,
    appearance: LineAppearance,
    width: u32,
    height: u32,
    point_capacity: u32,
    arc_segments: u32,
}

/// Curve compute a frame is about to encode, kept so an abandoned command
/// buffer can restore the same request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CurvePending {
    /// Only the indirect-args pass must run.
    Args,
    /// Flatten, scan, emit and args must all run.
    Expansion,
}

/// Pending compute flags for one path.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct CurveComputeState {
    expansion_pending: bool,
    args_pending: bool,
}

impl CurveComputeState {
    /// Compute that [`CurveResources::encode_compute`] would encode.
    pub(crate) const fn pending(self) -> Option<CurvePending> {
        if self.expansion_pending {
            Some(CurvePending::Expansion)
        } else if self.args_pending {
            Some(CurvePending::Args)
        } else {
            None
        }
    }

    pub(crate) const fn expansion_pending(self) -> bool {
        self.expansion_pending
    }

    pub(crate) fn request_args(&mut self) {
        self.args_pending = true;
    }

    pub(crate) fn request_expansion(&mut self) {
        self.expansion_pending = true;
        self.args_pending = true;
    }

    pub(crate) fn encoded(&mut self) {
        self.expansion_pending = false;
        self.args_pending = false;
    }

    /// Restore the request an abandoned encoder had marked encoded.
    pub(crate) fn abort(&mut self, pending: CurvePending) {
        match pending {
            CurvePending::Args => self.request_args(),
            CurvePending::Expansion => self.request_expansion(),
        }
    }
}

/// Resident GPU state for one path id.
pub(crate) struct CurveResources {
    preparer: CurvePreparer,
    limits: CurveLimits,
    render_layout: wgpu::BindGroupLayout,
    compute_layout: wgpu::BindGroupLayout,
    buffers: Option<CurveBuffers>,
    resident_expansion: Option<ExpansionKey>,
    written_params: Option<CurveParams>,
    resident_command_count: u32,
    written_render_key: Option<RenderKey>,
    compute: CurveComputeState,
    resident_data_revision: Option<Revision>,
}

impl CurveResources {
    pub(crate) fn new(
        limits: CurveLimits,
        render_layout: &wgpu::BindGroupLayout,
        compute_layout: &wgpu::BindGroupLayout,
    ) -> Result<Self, LineError> {
        Ok(Self {
            preparer: CurvePreparer::new(limits, CurveTolerance::default())?,
            limits,
            render_layout: render_layout.clone(),
            compute_layout: compute_layout.clone(),
            buffers: None,
            resident_expansion: None,
            written_params: None,
            resident_command_count: 0,
            written_render_key: None,
            compute: CurveComputeState::default(),
            resident_data_revision: None,
        })
    }

    pub(crate) fn status_buffer(&self) -> Option<&wgpu::Buffer> {
        self.buffers.as_ref().map(|buffers| &buffers.stats)
    }

    pub(crate) fn points_buffer(&self) -> Option<&wgpu::Buffer> {
        self.buffers.as_ref().map(|buffers| &buffers.points)
    }

    /// Resident generated-point capacity in points.
    pub(crate) fn point_capacity(&self) -> u32 {
        self.buffers.as_ref().map_or(0, |buffers| {
            u32::try_from(buffers.point_bytes / GENERATED_POINT_STRIDE_BYTES).unwrap_or(u32::MAX)
        })
    }

    pub(crate) fn update(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        uploads: &mut FrameUploads,
        input: CurveUpdateInput<'_>,
    ) -> Result<CurveUpdate, LineError> {
        let path = input.path;
        let view = input.view;
        let appearance = input.appearance;
        if input.limits != self.limits {
            self.preparer = CurvePreparer::new(input.limits, input.tolerance)?;
            self.limits = input.limits;
            self.resident_data_revision = None;
            self.resident_expansion = None;
            self.written_params = None;
            self.resident_command_count = 0;
        }
        let outcome = self.preparer.prepare(path, view, input.tolerance)?;
        let prepared = outcome.prepared;
        let command_count = prepared.command_count();
        let point_capacity = prepared.point_capacity();
        let arc_segments = arc_segments_for_half_width(f64::from(input.width_px * 0.5))?;
        let join_stride = u32::try_from(join_vertex_stride(arc_segments)).map_err(|_| {
            LineError::LimitExceeded {
                resource: "curve join stride",
                required: join_vertex_stride(arc_segments),
                limit: u64::from(u32::MAX),
            }
        })?;
        let cap_count =
            u32::try_from(prepared.cap_points().len()).map_err(|_| LineError::LimitExceeded {
                resource: "curve cap points",
                required: prepared.cap_points().len() as u64,
                limit: u64::from(u32::MAX),
            })?;
        let mut update = CurveUpdate {
            id: path.id(),
            appearance,
            cap_count,
            command_count,
            point_capacity,
            run_count: prepared.run_count(),
            command_upload_bytes: 0,
            bound_upload_bytes: 0,
            cap_upload_bytes: 0,
            uniform_upload_bytes: 0,
            buffer_creations: 0,
            scanned_commands: outcome.scanned_commands as u64,
            expansion_encoded: false,
        };
        if command_count == 0 || point_capacity == 0 {
            self.buffers = None;
            self.resident_expansion = None;
            self.written_params = None;
            self.written_render_key = None;
            self.compute = CurveComputeState::default();
            self.resident_data_revision = None;
            self.resident_command_count = 0;
            return Ok(update);
        }

        let required_commands = u64::from(command_count) * COMMAND_STRIDE_BYTES;
        let required_counts = u64::from(command_count) * 4;
        let required_points = u64::from(point_capacity) * GENERATED_POINT_STRIDE_BYTES;
        let required_run_ids = u64::from(point_capacity) * GENERATED_RUN_ID_STRIDE_BYTES;
        let required_caps = u64::from(cap_count) * GENERATED_POINT_STRIDE_BYTES;
        // A path whose runs are all closed has no cap centres. The cap buffer
        // still has to exist because the render bind group is built once, so it
        // is allocated at one point and never drawn from.
        let cap_bytes = required_caps.max(GENERATED_POINT_STRIDE_BYTES);
        let limit = storage_buffer_limit(device);
        let largest = [
            required_commands,
            required_counts,
            required_points,
            required_run_ids,
            cap_bytes,
        ]
        .into_iter()
        .max()
        .unwrap_or(0);
        if largest > limit {
            return Err(LineError::LimitExceeded {
                resource: "curve storage buffer bytes",
                required: largest,
                limit,
            });
        }
        let uniforms = LineUniforms::new(LineUniformInput {
            anchor_offset: view.anchor_offset(prepared.anchor()),
            scale: view.scale(),
            target: input.target,
            half_width: input.width_px * 0.5,
            appearance,
            arc_segments,
            color_srgb: path.style().color,
            point_count: point_capacity,
            point_base: 0,
        })?;
        let rebuilt = match self.buffers.as_mut() {
            Some(buffers) => ensure_buffers(
                buffers,
                device,
                &self.render_layout,
                &self.compute_layout,
                required_commands,
                required_counts,
                required_points,
                required_run_ids,
                cap_bytes,
                limit,
            )?,
            None => {
                self.buffers = Some(create_buffers(
                    device,
                    &self.render_layout,
                    &self.compute_layout,
                    required_commands,
                    required_counts,
                    required_points,
                    required_run_ids,
                    cap_bytes,
                    limit,
                )?);
                CurveRebuilt {
                    commands: true,
                    counts: true,
                    points: true,
                    caps: true,
                }
            }
        };
        if rebuilt.any() {
            update.buffer_creations += 1;
        }

        let buffers = self
            .buffers
            .as_ref()
            .ok_or(LineError::InvalidConfiguration {
                name: "curve buffers",
            })?;
        let data_changed =
            outcome.data_changed || self.resident_data_revision != Some(prepared.data_revision());
        if data_changed || rebuilt.commands {
            write_commands(queue, uploads, &buffers.commands, prepared)?;
            update.command_upload_bytes = required_commands;
            self.resident_data_revision = Some(prepared.data_revision());
        }
        if (data_changed || rebuilt.caps) && cap_count > 0 {
            write_local_points(queue, uploads, &buffers.caps, prepared.cap_points())?;
            update.cap_upload_bytes = required_caps;
        }
        if data_changed || rebuilt.counts || outcome.capacity_changed {
            write_u32s(queue, uploads, &buffers.counts, prepared.bounds())?;
            update.bound_upload_bytes = required_counts;
        }
        self.resident_command_count = command_count;

        let cap_vertices = cap_vertex_count(arc_segments, cap_count)?;
        let expansion_key = ExpansionKey {
            data: prepared.data_revision(),
            scale: view.scale(),
            tolerance_px: prepared.tolerance_px(),
            max_depth: prepared.max_depth(),
            max_leaves: prepared.max_segments_per_curve(),
            point_capacity,
            join_stride,
        };
        let params = CurveParams {
            scale: [view.scale()[0] as f32, view.scale()[1] as f32],
            tolerance_px: prepared.tolerance_px() as f32,
            max_depth: prepared.max_depth(),
            command_count,
            max_leaves: prepared.max_segments_per_curve(),
            point_capacity,
            join_stride,
            cap_vertices,
        };
        let expansion_changed = self.resident_expansion != Some(expansion_key);
        if expansion_changed || self.written_params != Some(params) {
            if !params.scale.iter().all(|value| value.is_finite())
                || !params.tolerance_px.is_finite()
                || params.tolerance_px <= 0.0
                || params.command_count == 0
            {
                return Err(LineError::InvalidConfiguration {
                    name: "curve compute parameters",
                });
            }
            uploads.write(queue, &buffers.params, 0, &params.to_bytes());
            self.written_params = Some(params);
            self.compute.request_args();
            if expansion_changed {
                self.resident_expansion = Some(expansion_key);
                self.compute.request_expansion();
            }
        }

        let render_key = RenderKey {
            data: prepared.data_revision(),
            style: path.style(),
            view: *view,
            appearance,
            width: input.target.width,
            height: input.target.height,
            point_capacity,
            arc_segments,
        };
        if self.written_render_key != Some(render_key) {
            uploads.write(queue, &buffers.uniform, 0, &uniforms.to_bytes());
            self.written_render_key = Some(render_key);
            update.uniform_upload_bytes = UNIFORM_BYTES;
        }
        update.expansion_encoded = self.compute.expansion_pending();
        Ok(update)
    }
}

/// Vertex count of the round-cap fan drawn through indirect arguments.
///
/// CPU-owned cap centres determine this count. The compute parameter block
/// carries it to the args pass, which suppresses caps on any expansion failure.
fn cap_vertex_count(arc_segments: u32, cap_count: u32) -> Result<u32, LineError> {
    let vertices = 3_u64
        .checked_mul(u64::from(arc_segments))
        .and_then(|value| value.checked_mul(u64::from(cap_count)))
        .ok_or(LineError::LimitExceeded {
            resource: "curve cap vertices",
            required: u64::MAX,
            limit: u64::from(u32::MAX),
        })?;
    u32::try_from(vertices).map_err(|_| LineError::LimitExceeded {
        resource: "curve cap vertices",
        required: vertices,
        limit: u64::from(u32::MAX),
    })
}

impl CurveResources {
    /// Compute this path would encode if [`Self::encode_compute`] were called.
    ///
    /// `None` means no resident buffers or nothing pending. The integration
    /// route records this before encoding so an abandoned encoder can restore
    /// exactly the same request.
    pub(crate) fn pending_compute(&self) -> Option<CurvePending> {
        self.buffers.as_ref()?;
        self.compute.pending()
    }

    /// Mark the compute recorded by [`Self::pending_compute`] as unencoded.
    ///
    /// A tessellation-only request keeps the resident expansion flags clear.
    pub(crate) fn abort_compute(&mut self, pending: CurvePending) {
        if self.buffers.is_some() {
            self.compute.abort(pending);
        }
    }

    pub(crate) fn encode_compute(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        pipelines: &CurvePipelines,
    ) -> Result<(), LineError> {
        let Some(pending) = self.compute.pending() else {
            return Ok(());
        };
        let buffers = self
            .buffers
            .as_ref()
            .ok_or(LineError::InvalidConfiguration {
                name: "curve buffers",
            })?;
        let groups = self
            .resident_command_count
            .div_ceil(COMMAND_WORKGROUP)
            .max(1);
        if pending == CurvePending::Expansion {
            encoder.clear_buffer(&buffers.stats, 0, Some(CURVE_STATS_BYTES));
            // Zero is not a valid generated run id, so the cleared tail never
            // looks like a continuation of the last run.
            encoder.clear_buffer(&buffers.run_ids, 0, None);
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("PlotQ curve flatten"),
                timestamp_writes: None,
            });
            pass.set_bind_group(0, &buffers.compute_group, &[]);
            pass.set_pipeline(&pipelines.count);
            pass.dispatch_workgroups(groups, 1, 1);
            pass.set_pipeline(&pipelines.scan);
            pass.dispatch_workgroups(1, 1, 1);
            pass.set_pipeline(&pipelines.emit);
            pass.dispatch_workgroups(groups, 1, 1);
            pass.set_pipeline(&pipelines.args);
            pass.dispatch_workgroups(1, 1, 1);
        } else {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("PlotQ curve args"),
                timestamp_writes: None,
            });
            pass.set_bind_group(0, &buffers.compute_group, &[]);
            pass.set_pipeline(&pipelines.args);
            pass.dispatch_workgroups(1, 1, 1);
        }
        self.compute.encoded();
        Ok(())
    }

    pub(crate) fn encode_render(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        pipelines: &LinePipelines,
        cap: LineCap,
        join: LineJoin,
        cap_count: u32,
    ) -> Result<(), LineError> {
        let buffers = self
            .buffers
            .as_ref()
            .ok_or(LineError::InvalidConfiguration {
                name: "curve buffers",
            })?;
        pass.set_bind_group(0, &buffers.render_group, &[0]);
        pass.set_pipeline(&pipelines.segment);
        pass.draw_indirect(&buffers.args, 0);
        match join {
            LineJoin::Round => {
                pass.set_pipeline(&pipelines.disc_join);
                pass.draw_indirect(&buffers.args, 2 * INDIRECT_RECORD_BYTES);
            }
            LineJoin::Miter | LineJoin::Bevel => {
                pass.set_pipeline(&pipelines.join);
                pass.draw_indirect(&buffers.args, INDIRECT_RECORD_BYTES);
            }
        }
        if cap == LineCap::Round && cap_count > 0 {
            // The args pass already zeroed this record when the expansion hit a
            // limit, so caps cannot survive a suppressed stroke.
            pass.set_pipeline(&pipelines.disc_cap);
            pass.set_bind_group(0, &buffers.cap_group, &[0]);
            pass.draw_indirect(&buffers.args, 3 * INDIRECT_RECORD_BYTES);
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::{
        COMMAND_STRIDE_BYTES, CURVE_PARAMS_BYTES, CurveComputeState, CurveParams, CurvePending,
        CurveStatus,
    };

    #[test]
    fn command_stride_matches_wgsl_layout() {
        let command = super::super::types::CurveCommand {
            p0: [1.0, 2.0],
            p1: [3.0, 4.0],
            p2: [5.0, 6.0],
            p3: [7.0, 8.0],
            run_id: 9,
            flags: 1,
        };
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&command.p0[0].to_le_bytes());
        bytes.extend_from_slice(&command.p0[1].to_le_bytes());
        bytes.extend_from_slice(&command.p1[0].to_le_bytes());
        bytes.extend_from_slice(&command.p1[1].to_le_bytes());
        bytes.extend_from_slice(&command.p2[0].to_le_bytes());
        bytes.extend_from_slice(&command.p2[1].to_le_bytes());
        bytes.extend_from_slice(&command.p3[0].to_le_bytes());
        bytes.extend_from_slice(&command.p3[1].to_le_bytes());
        bytes.extend_from_slice(&command.run_id.to_le_bytes());
        bytes.extend_from_slice(&command.flags.to_le_bytes());
        assert_eq!(bytes.len() as u64, COMMAND_STRIDE_BYTES);
        assert_eq!(std::mem::size_of::<super::super::types::CurveCommand>(), 40);
    }

    #[test]
    fn parameter_block_is_48_bytes() {
        let params = CurveParams {
            scale: [2.0, -3.0],
            tolerance_px: 0.25,
            max_depth: 16,
            command_count: 7,
            max_leaves: 4096,
            point_capacity: 1024,
            join_stride: 21,
            cap_vertices: 96,
        };
        let bytes = params.to_bytes();
        assert_eq!(bytes.len(), CURVE_PARAMS_BYTES as usize);
        assert_eq!(CURVE_PARAMS_BYTES, 48);
        assert_eq!(
            u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]),
            16
        );
        assert_eq!(
            u32::from_le_bytes([bytes[32], bytes[33], bytes[34], bytes[35]]),
            96
        );
    }

    #[test]
    fn cap_vertices_cover_every_arc_segment() -> Result<(), Box<dyn std::error::Error>> {
        // 3 vertices per arc segment, one fan per cap centre.
        assert_eq!(super::cap_vertex_count(8, 5)?, 120);
        assert_eq!(super::cap_vertex_count(8, 0)?, 0);
        assert!(super::cap_vertex_count(u32::MAX, 2).is_err());
        Ok(())
    }

    #[test]
    fn status_bits_are_independent() {
        assert!(CurveStatus::default().is_clean());
        let status = CurveStatus {
            bits: CurveStatus::DEPTH | CurveStatus::CAPACITY,
            points: 3,
        };
        assert!(!status.is_clean());
        assert_eq!(status.bits & CurveStatus::LEAVES, 0);
    }

    #[test]
    fn aborted_expansion_is_encoded_again_on_the_same_revision() {
        let mut compute = CurveComputeState::default();
        assert_eq!(compute.pending(), None);

        // First frame: the whole chain is pending, then encoded into a command
        // buffer that is never submitted.
        compute.request_expansion();
        assert_eq!(compute.pending(), Some(CurvePending::Expansion));
        compute.encoded();
        assert_eq!(compute.pending(), None);
        compute.abort(CurvePending::Expansion);
        assert_eq!(
            compute.pending(),
            Some(CurvePending::Expansion),
            "the retry with the same revision must run the whole chain again"
        );
        compute.encoded();
        assert_eq!(compute.pending(), None);
    }

    #[test]
    fn aborted_args_pass_keeps_the_resident_expansion() {
        let mut compute = CurveComputeState::default();
        compute.request_args();
        assert_eq!(compute.pending(), Some(CurvePending::Args));
        compute.encoded();
        compute.abort(CurvePending::Args);
        assert_eq!(
            compute.pending(),
            Some(CurvePending::Args),
            "only the args pass must be re-encoded"
        );
        assert!(!compute.expansion_pending());
        compute.encoded();

        // A path whose compute was already resident is not part of the abort
        // record and stays clean.
        assert_eq!(compute.pending(), None);
    }
}
