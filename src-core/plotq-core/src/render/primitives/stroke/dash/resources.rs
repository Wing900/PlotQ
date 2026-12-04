//! Per-line dash GPU state: phase scan, tessellation buffers and pipelines.

use std::ops::Range;

use crate::model::Revision;
use crate::render::core::memory::upload::FrameUploads;

use super::super::{LineCap, LineError, LineJoin, LineTargetInfo, LineView};
use super::{GeometryKey, LineDash, MAX_DASH_INTERVALS, PhaseKey, ScaledDash, interval_at_phase};

use super::buffers::{
    DashBuffers, create_finalize_bind_group, create_render_bind_group, create_scan_bind_group,
    create_storage, create_tessellate_bind_group, grow_bytes, storage_limit,
};
use super::cache::DashKeyState;
use super::encoding::{DashUniforms, pack_pattern, pack_run_ranges};
use super::pipeline::{DashLayouts, DashPipelines};

pub(super) const DASH_UNIFORM_BYTES: u64 = 96;
pub(super) const COUNTER_BYTES: u64 = 4;
pub(super) const DRAW_ARGS_BYTES: u64 = 16;
pub(super) const PATTERN_VALUES: usize = MAX_DASH_INTERVALS + 1 + MAX_DASH_INTERVALS;
pub(super) const PATTERN_BYTES: u64 = (PATTERN_VALUES * 4) as u64;
pub(super) const MIN_STORAGE_BYTES: u64 = 256;

/// Work counters consumed by line preparation.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct DashUpdate {
    pub(crate) vertex_bound: u64,
    pub(crate) buffer_creations: u32,
    pub(crate) upload_bytes: u64,
    pub(crate) scan_points: u64,
    pub(crate) tessellations: u32,
}

/// Inputs for one dash update. All CPU point work is already finished.
pub(crate) struct DashUpdateInput<'a> {
    pub(crate) dash: LineDash,
    pub(crate) view: LineView,
    pub(crate) width_points: f64,
    pub(crate) width_px: f32,
    pub(crate) target: LineTargetInfo,
    pub(crate) points: &'a wgpu::Buffer,
    pub(crate) run_ids: &'a wgpu::Buffer,
    pub(crate) point_count: usize,
    pub(crate) runs: &'a [Range<u32>],
    pub(crate) data_revision: Revision,
    pub(crate) anchor: [f64; 2],
    pub(crate) data_total_length: f64,
    pub(crate) point_buffer_epoch: u64,
    pub(crate) color_srgb: [f32; 4],
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct UniformKey {
    data_revision: Revision,
    anchor_bits: [u64; 2],
    scale_bits: [u64; 2],
    viewport: [u32; 2],
    half_width_bits: u32,
    miter_limit_bits: u32,
    color_bits: [u32; 4],
    point_count: u32,
    run_count: u32,
    cap: LineCap,
    join: LineJoin,
    period_bits: u32,
    offset_bits: u32,
    interval_count: u32,
    arc_segments: u32,
    vertex_capacity: u32,
}

/// Dash compute a frame is about to encode, kept so an abandoned command buffer
/// can restore the same request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DashPending {
    /// The phase scan and every downstream pass must run.
    Scan,
    /// The resident phase is still valid; only tessellation must run.
    Tessellate,
}

/// Per-line dash state. Solid lines never construct this value.
pub(crate) struct DashState {
    layouts: DashLayouts,
    buffers: Option<DashBuffers>,
    scaled: Option<ScaledDash>,
    keys: DashKeyState,
    last_uniform_key: Option<UniformKey>,
    last_pattern_key: Option<GeometryKey>,
    last_run_revision: Option<Revision>,
    point_buffer_epoch: Option<u64>,
}

impl DashState {
    pub(crate) fn new(layouts: DashLayouts) -> Self {
        Self {
            layouts,
            buffers: None,
            scaled: None,
            keys: DashKeyState::default(),
            last_uniform_key: None,
            last_pattern_key: None,
            last_run_revision: None,
            point_buffer_epoch: None,
        }
    }

    /// Compute this line would encode if [`Self::encode_compute`] were called.
    ///
    /// `None` means either no resident buffers or the resident keys already
    /// describe the pending request. The integration route records this before
    /// encoding so an abandoned encoder can restore exactly the same request.
    pub(crate) fn pending_compute(&self) -> Option<DashPending> {
        self.buffers.as_ref()?;
        if self.keys.needs_scan {
            Some(DashPending::Scan)
        } else if self.keys.needs_tessellate {
            Some(DashPending::Tessellate)
        } else {
            None
        }
    }

    /// Mark the compute recorded by [`Self::pending_compute`] as unencoded.
    ///
    /// This is the abort side of the submit protocol: the command buffer was
    /// dropped, so the next request with the same revision must encode the same
    /// passes again. A resident phase survives a tessellation-only abort.
    pub(crate) fn abort_compute(&mut self, pending: DashPending) {
        if self.buffers.is_none() {
            return;
        }
        match pending {
            DashPending::Scan => self.keys.invalidate_all(),
            DashPending::Tessellate => self.keys.invalidate_geometry(),
        }
    }

    pub(crate) fn update(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        uploads: &mut FrameUploads,
        input: DashUpdateInput<'_>,
    ) -> Result<DashUpdate, LineError> {
        let half_width_px = input.width_px * 0.5;
        let mut scaled = input
            .dash
            .scale(input.width_points, input.view.dpi(), half_width_px)?;
        if input.dash.device_bounded {
            let limits = device.limits();
            scaled.vertex_limit = (limits
                .max_buffer_size
                .min(limits.max_storage_buffer_binding_size)
                / 8)
            .min(u64::from(u32::MAX));
            scaled.screen_limit = f64::MAX;
        }
        let scale = input.view.scale();
        let bound = scaled.vertex_bound(
            input.point_count,
            input.runs.len(),
            input.data_total_length,
            scale,
        )?;
        let vertex_capacity = u32::try_from(bound).map_err(|_| LineError::LimitExceeded {
            resource: "dash vertices",
            required: bound,
            limit: u64::from(u32::MAX),
        })?;
        let anchor_offset = input.view.anchor_offset(input.anchor);
        let phase_key = PhaseKey {
            data_revision: input.data_revision,
            scale_bits: [scale[0].to_bits(), scale[1].to_bits()],
            period_bits: scaled.period_px.to_bits(),
        };
        let geometry_key = GeometryKey::new(
            phase_key,
            scaled,
            half_width_px,
            input.width_points,
            input.view.dpi(),
        );
        let point_count =
            u32::try_from(input.point_count).map_err(|_| LineError::LimitExceeded {
                resource: "points",
                required: input.point_count as u64,
                limit: u64::from(u32::MAX),
            })?;
        let run_count = u32::try_from(input.runs.len()).map_err(|_| LineError::LimitExceeded {
            resource: "runs",
            required: input.runs.len() as u64,
            limit: u64::from(u32::MAX),
        })?;
        let mut buffer_creations = 0_u32;
        let buffers_missing = self.buffers.is_none();
        let point_epoch_changed = self.point_buffer_epoch != Some(input.point_buffer_epoch);
        let mut upload_bytes = 0;

        // Base buffers and vertex storage have different invalidation
        // contracts. A cap/join change can grow the vertex capacity while the
        // phase scan and run ranges stay valid, so grow only the vertex buffer
        // and its bind groups in that case.
        let need_base_buffers = buffers_missing
            || point_epoch_changed
            || self.buffers.as_ref().is_some_and(|buffers| {
                buffers.cumdist_capacity < (input.point_count as u64) * 4
                    || buffers.run_range_capacity < (input.runs.len() as u64) * 8
                    || buffers.run_count != run_count
                    || buffers.point_count != point_count
            });
        let need_vertex_growth = !need_base_buffers
            && self
                .buffers
                .as_ref()
                .is_some_and(|buffers| buffers.vertex_capacity < bound);
        if need_base_buffers {
            self.ensure_buffers(
                device,
                input.points,
                input.run_ids,
                input.point_count,
                input.runs.len(),
                bound,
                run_count,
                point_count,
            )?;
            buffer_creations += 1;
        } else if need_vertex_growth {
            self.ensure_vertex_capacity(device, input.points, input.run_ids, bound)?;
            buffer_creations += 1;
        }
        // Buffer creation invalidated resident compute in the helper methods;
        // request() now decides which passes are needed for this preparation.
        let (needs_scan, needs_tessellate) = self.keys.request(
            buffers_missing,
            point_epoch_changed,
            phase_key,
            geometry_key,
        );
        self.point_buffer_epoch = Some(input.point_buffer_epoch);
        self.scaled = Some(scaled);

        let buffers = self
            .buffers
            .as_ref()
            .ok_or(LineError::InvalidConfiguration {
                name: "dash buffers",
            })?;

        if needs_scan && self.last_run_revision != Some(input.data_revision) {
            let ranges = pack_run_ranges(input.runs)?;
            uploads.write(queue, &buffers.run_ranges, 0, &ranges);
            upload_bytes += ranges.len() as u64;
            self.last_run_revision = Some(input.data_revision);
        }
        // Pattern data is CPU state, not draw state. Keep it consistent with
        // the requested geometry even when the tessellation itself is cached.
        if self.last_pattern_key != Some(geometry_key) {
            let pattern = pack_pattern(&scaled)?;
            uploads.write(queue, &buffers.pattern, 0, &pattern);
            upload_bytes += pattern.len() as u64;
            self.last_pattern_key = Some(geometry_key);
        }

        let key = UniformKey {
            data_revision: input.data_revision,
            anchor_bits: [anchor_offset[0].to_bits(), anchor_offset[1].to_bits()],
            scale_bits: [scale[0].to_bits(), scale[1].to_bits()],
            viewport: [input.target.width, input.target.height],
            half_width_bits: half_width_px.to_bits(),
            miter_limit_bits: scaled.miter_limit.to_bits(),
            color_bits: input.color_srgb.map(f32::to_bits),
            point_count,
            run_count,
            cap: scaled.cap,
            join: scaled.join,
            period_bits: scaled.period_px.to_bits(),
            offset_bits: scaled.offset_phase_px.to_bits(),
            interval_count: scaled.interval_count,
            arc_segments: scaled.arc_segments,
            vertex_capacity,
        };
        if self.last_uniform_key != Some(key) {
            let uniforms = DashUniforms::new(
                anchor_offset,
                scale,
                input.target,
                half_width_px,
                scaled,
                input.color_srgb,
                point_count,
                run_count,
                vertex_capacity,
            )?;
            uploads.write(queue, &buffers.uniform, 0, &uniforms.to_bytes());
            self.last_uniform_key = Some(key);
            upload_bytes += DASH_UNIFORM_BYTES;
        }

        Ok(DashUpdate {
            vertex_bound: bound,
            buffer_creations,
            upload_bytes,
            scan_points: if needs_scan {
                input.point_count as u64
            } else {
                0
            },
            tessellations: u32::from(needs_tessellate),
        })
    }

    /// Grow only the generated-vertex storage. The phase scan, run ranges and
    /// scan bind group remain resident, so cap/join changes do not rescan the
    /// path and pan still performs no compute.
    fn ensure_vertex_capacity(
        &mut self,
        device: &wgpu::Device,
        points: &wgpu::Buffer,
        run_ids: &wgpu::Buffer,
        vertex_bound: u64,
    ) -> Result<(), LineError> {
        let old = self
            .buffers
            .as_ref()
            .ok_or(LineError::InvalidConfiguration {
                name: "dash buffers",
            })?;
        let vertex_bytes = grow_bytes(vertex_bound * 8, storage_limit(device))?;
        let actual_vertex_capacity = vertex_bytes / 8;
        if actual_vertex_capacity > u64::from(u32::MAX) {
            return Err(LineError::LimitExceeded {
                resource: "dash vertices",
                required: actual_vertex_capacity,
                limit: u64::from(u32::MAX),
            });
        }
        let vertices = create_storage(device, "PlotQ dash vertices", vertex_bytes);
        let tessellate_bind_group = create_tessellate_bind_group(
            device,
            &self.layouts.tessellate,
            &old.uniform,
            points,
            &old.run_ranges,
            &old.cumdist,
            &vertices,
            &old.counter,
            &old.pattern,
            run_ids,
        );
        let render_bind_group =
            create_render_bind_group(device, &self.layouts.render, &old.uniform, &vertices);
        let buffers = self
            .buffers
            .as_mut()
            .ok_or(LineError::InvalidConfiguration {
                name: "dash buffers",
            })?;
        buffers.vertices = vertices;
        buffers.tessellate_bind_group = tessellate_bind_group;
        buffers.render_bind_group = render_bind_group;
        buffers.vertex_capacity = actual_vertex_capacity;
        self.last_uniform_key = None;
        self.keys.invalidate_geometry();
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn ensure_buffers(
        &mut self,
        device: &wgpu::Device,
        points: &wgpu::Buffer,
        run_ids: &wgpu::Buffer,
        point_count: usize,
        run_count: usize,
        vertex_bound: u64,
        run_count_u32: u32,
        point_count_u32: u32,
    ) -> Result<(), LineError> {
        let limit = storage_limit(device);
        let cumdist_bytes = grow_bytes((point_count as u64) * 4, limit)?;
        let run_range_bytes = grow_bytes((run_count as u64) * 8, limit)?;
        let vertex_bytes = grow_bytes(vertex_bound * 8, limit)?;
        let actual_vertex_capacity = vertex_bytes / 8;
        if actual_vertex_capacity > u64::from(u32::MAX) {
            return Err(LineError::LimitExceeded {
                resource: "dash vertices",
                required: actual_vertex_capacity,
                limit: u64::from(u32::MAX),
            });
        }
        let cumdist = create_storage(device, "PlotQ dash phase", cumdist_bytes);
        let run_ranges = create_storage(device, "PlotQ dash runs", run_range_bytes);
        let vertices = create_storage(device, "PlotQ dash vertices", vertex_bytes);
        let pattern = create_storage(device, "PlotQ dash pattern", PATTERN_BYTES);
        let counter = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("PlotQ dash counter"),
            size: COUNTER_BYTES,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let args = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("PlotQ dash draw args"),
            size: DRAW_ARGS_BYTES,
            usage: wgpu::BufferUsages::STORAGE
                | wgpu::BufferUsages::INDIRECT
                | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("PlotQ dash uniform"),
            size: DASH_UNIFORM_BYTES,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let scan_bind_group = create_scan_bind_group(
            device,
            &self.layouts.scan,
            &uniform,
            points,
            &run_ranges,
            &cumdist,
        );
        let tessellate_bind_group = create_tessellate_bind_group(
            device,
            &self.layouts.tessellate,
            &uniform,
            points,
            &run_ranges,
            &cumdist,
            &vertices,
            &counter,
            &pattern,
            run_ids,
        );
        let finalize_bind_group =
            create_finalize_bind_group(device, &self.layouts.finalize, &uniform, &counter, &args);
        let render_bind_group =
            create_render_bind_group(device, &self.layouts.render, &uniform, &vertices);
        self.buffers = Some(DashBuffers {
            cumdist,
            run_ranges,
            vertices,
            counter,
            args,
            uniform,
            pattern,
            scan_bind_group,
            tessellate_bind_group,
            finalize_bind_group,
            render_bind_group,
            cumdist_capacity: cumdist_bytes,
            run_range_capacity: run_range_bytes,
            vertex_capacity: actual_vertex_capacity,
            run_count: run_count_u32,
            point_count: point_count_u32,
        });
        self.last_run_revision = None;
        self.last_uniform_key = None;
        self.last_pattern_key = None;
        self.keys.invalidate_all();
        Ok(())
    }

    /// Encode the scan/tessellate/finalize compute passes.
    ///
    /// Returns `true` if any compute pass was encoded. Callers must invoke this
    /// before beginning the render pass.
    pub(crate) fn encode_compute(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        pipelines: &DashPipelines,
    ) -> Result<bool, LineError> {
        let Some(buffers) = self.buffers.as_ref() else {
            return Ok(false);
        };
        let mut encoded = false;
        if self.keys.needs_scan {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("PlotQ dash phase scan"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&pipelines.scan);
            pass.set_bind_group(0, &buffers.scan_bind_group, &[]);
            pass.dispatch_workgroups(buffers.run_count, 1, 1);
            encoded = true;
        }
        if self.keys.needs_tessellate {
            // Counter and indirect args must be cleared in the same encoder
            // and before the tessellation that consumes/produces them. Doing
            // this in prepare would destroy a resident draw when a later
            // prepare request returns to the cached geometry.
            encoder.clear_buffer(&buffers.counter, 0, None);
            encoder.clear_buffer(&buffers.args, 0, None);
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("PlotQ dash tessellate"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&pipelines.tessellate);
            pass.set_bind_group(0, &buffers.tessellate_bind_group, &[]);
            pass.dispatch_workgroups(buffers.point_count.div_ceil(256), 1, 1);
            encoded = true;
            drop(pass);
            let mut finalize = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("PlotQ dash finalize"),
                timestamp_writes: None,
            });
            finalize.set_pipeline(&pipelines.finalize);
            finalize.set_bind_group(0, &buffers.finalize_bind_group, &[]);
            finalize.dispatch_workgroups(1, 1, 1);
        }
        self.keys.commit()?;
        Ok(encoded)
    }

    /// Bind the prepared dash geometry and issue one indirect draw.
    pub(crate) fn encode_render(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        pipelines: &DashPipelines,
    ) -> Result<(), LineError> {
        if self.keys.needs_scan || self.keys.needs_tessellate {
            return Err(LineError::InvalidConfiguration {
                name: "dash compute not encoded",
            });
        }
        let buffers = self
            .buffers
            .as_ref()
            .ok_or(LineError::InvalidConfiguration {
                name: "dash buffers",
            })?;
        pass.set_pipeline(&pipelines.render);
        pass.set_bind_group(0, &buffers.render_bind_group, &[]);
        pass.draw_indirect(&buffers.args, 0);
        Ok(())
    }
}

// Keep the CPU interval rule referenced by this module's tests and by future
// diagnostics. The shader implements the same exclusive-upper-bound rule.
#[allow(dead_code)]
fn cpu_interval(phase: f32, scaled: &ScaledDash) -> u32 {
    interval_at_phase(phase, &scaled.prefix_px, scaled.period_px)
}

#[cfg(test)]
mod tests {
    use super::{DashKeyState, DashUniforms, GeometryKey, PATTERN_VALUES, PhaseKey, pack_pattern};
    use crate::model::Revision;
    use crate::render::primitives::stroke::dash::LineDash;
    use crate::render::primitives::stroke::pipeline::LineTargetInfo;
    use crate::render::primitives::stroke::{LineCap, LineJoin};

    fn scaled(pattern: &[f64], lw: f64) -> crate::render::primitives::stroke::dash::ScaledDash {
        match LineDash::new(pattern, 0.0, LineCap::Round, LineJoin::Round, 4.0)
            .and_then(|dash| dash.scale(lw, 100.0, 3.0))
        {
            Ok(value) => value,
            Err(error) => panic!("dash scale failed: {error}"),
        }
    }

    #[test]
    fn repeated_prepare_keeps_unencoded_compute_resident() {
        let phase = PhaseKey {
            data_revision: Revision::default(),
            scale_bits: [64.0_f64.to_bits(), 48.0_f64.to_bits()],
            period_bits: 25.0_f32.to_bits(),
        };
        let geometry = GeometryKey {
            phase,
            intervals_px: [0.0; crate::render::primitives::stroke::dash::MAX_DASH_INTERVALS],
            interval_count: 0,
            offset_phase_px: 0.0,
            half_width_bits: 3.0_f32.to_bits(),
            arc_segments: 16,
            cap: LineCap::Butt,
            join: LineJoin::Miter,
            miter_limit_bits: 4.0_f32.to_bits(),
        };
        let mut keys = DashKeyState::default();
        // First preparation has no resident compute.
        assert_eq!(keys.request(true, false, phase, geometry), (true, true));
        // A second preparation with identical parameters must not clear the
        // first preparation's still-unencoded scan/tessellate work.
        assert_eq!(keys.request(false, false, phase, geometry), (true, true));
        assert!(keys.commit().is_ok());
        assert_eq!(keys.request(false, false, phase, geometry), (false, false));

        // A geometry-only change keeps the resident phase scan.
        let changed = GeometryKey {
            offset_phase_px: 1.0,
            ..geometry
        };
        assert_eq!(keys.request(false, false, phase, changed), (false, true));
        assert!(keys.commit().is_ok());
        assert_eq!(keys.request(false, false, phase, changed), (false, false));

        // Growing only the vertex buffer invalidates geometry, not the scan.
        keys.invalidate_geometry();
        assert!(!keys.needs_scan);
        assert!(keys.needs_tessellate);
        assert_eq!(keys.request(false, false, phase, changed), (false, true));
    }

    #[test]
    fn aborted_compute_is_encoded_again_on_the_same_revision() {
        let phase = PhaseKey {
            data_revision: Revision::default(),
            scale_bits: [64.0_f64.to_bits(), 48.0_f64.to_bits()],
            period_bits: 25.0_f32.to_bits(),
        };
        let geometry = GeometryKey {
            phase,
            intervals_px: [0.0; crate::render::primitives::stroke::dash::MAX_DASH_INTERVALS],
            interval_count: 0,
            offset_phase_px: 0.0,
            half_width_bits: 3.0_f32.to_bits(),
            arc_segments: 16,
            cap: LineCap::Butt,
            join: LineJoin::Miter,
            miter_limit_bits: 4.0_f32.to_bits(),
        };
        let mut keys = DashKeyState::default();

        // First frame: both passes are pending, then encoded into a command
        // buffer that is never submitted.
        assert_eq!(keys.request(true, false, phase, geometry), (true, true));
        assert!(keys.commit().is_ok());
        keys.invalidate_all();
        assert_eq!(
            keys.request(false, false, phase, geometry),
            (true, true),
            "the retry with the same revision must encode both passes again"
        );
        assert!(keys.commit().is_ok());
        assert_eq!(keys.request(false, false, phase, geometry), (false, false));

        // Update frame: the resident phase stays valid, only tessellation is
        // pending. Aborting keeps the phase and restores tessellation.
        let changed = GeometryKey {
            offset_phase_px: 1.0,
            ..geometry
        };
        assert_eq!(keys.request(false, false, phase, changed), (false, true));
        assert!(keys.commit().is_ok());
        keys.invalidate_geometry();
        let (scan, tessellate) = keys.request(false, false, phase, changed);
        assert!(!scan, "a resident phase must survive a tessellation abort");
        assert!(tessellate, "the retry must re-encode tessellation");
        assert!(keys.commit().is_ok());
        assert_eq!(keys.request(false, false, phase, changed), (false, false));
    }

    #[test]
    fn uniform_bytes_match_wgsl_offsets() {
        let scaled = scaled(&[6.0, 3.0], 1.0);
        let uniforms = match DashUniforms::new(
            [1.0, 2.0],
            [64.0, 48.0],
            LineTargetInfo {
                width: 640,
                height: 480,
                sample_count: 4,
            },
            3.0,
            scaled,
            [0.0, 0.0, 0.0, 1.0],
            7,
            2,
            1024,
        ) {
            Ok(value) => value,
            Err(error) => panic!("dash uniform failed: {error}"),
        };
        let bytes = uniforms.to_bytes();
        assert_eq!(bytes.len(), 96);
        let f32_at = |offset: usize| {
            let mut slot = [0_u8; 4];
            slot.copy_from_slice(&bytes[offset..offset + 4]);
            f32::from_le_bytes(slot)
        };
        let u32_at = |offset: usize| {
            let mut slot = [0_u8; 4];
            slot.copy_from_slice(&bytes[offset..offset + 4]);
            u32::from_le_bytes(slot)
        };
        assert_eq!(f32_at(0), 1.0);
        assert_eq!(f32_at(8), 64.0);
        assert_eq!(u32_at(48), 7);
        assert_eq!(u32_at(52), 2);
        assert_eq!(u32_at(56), 1);
        assert_eq!(u32_at(60), 2);
        assert_eq!(u32_at(72), 1024);
    }

    #[test]
    fn pattern_pack_places_prefix_after_fixed_interval_slots() {
        let scaled = scaled(&[6.0, 3.0], 1.0);
        let bytes = match pack_pattern(&scaled) {
            Ok(value) => value,
            Err(error) => panic!("pattern failed: {error}"),
        };
        assert_eq!(bytes.len(), PATTERN_VALUES * 4);
        let value_at = |index: usize| {
            let mut slot = [0_u8; 4];
            slot.copy_from_slice(&bytes[index * 4..index * 4 + 4]);
            f32::from_le_bytes(slot)
        };
        assert_eq!(value_at(0), scaled.intervals_px[0]);
        assert_eq!(value_at(16), 0.0);
        assert!((value_at(17) - scaled.intervals_px[0]).abs() < 1e-6);
    }
}
