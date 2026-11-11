use std::ops::Range;

use crate::model::{Line2D, LineStyle, Revision};

use super::LineError;
use super::pipeline::LineTargetInfo;
use super::prepare::{LinePreparer, LineView, PreparedLine};
use super::{LineAppearance, LineCap, LineJoin};

/// Byte stride of one anchor-local `vec2<f32>` point.
pub const POINT_STRIDE_BYTES: u64 = 8;

/// Byte stride of one run id.
pub const RUN_ID_STRIDE_BYTES: u64 = 4;

/// Virtual vertices per node in one triangle-strip pass.
pub const VERTICES_PER_NODE: u64 = 6;

/// Uniform buffer size including explicit padding.
pub const UNIFORM_BYTES: u64 = 64;

/// Smallest number of fan sectors used for one Round cap/join disc.
pub(crate) const MIN_ARC_SEGMENTS: u32 = 8;

/// Largest number of fan sectors used for one Round cap/join disc.
pub(crate) const MAX_ARC_SEGMENTS: u32 = 32;

/// Target maximum chord sagitta for a Round disc, in physical pixels.
pub(crate) const ARC_SAGITTA_PX: f64 = 0.2;

const MIN_BUFFER_BYTES: u64 = 256;

/// Capacity and draw-size plan for one prepared line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineResourcePlan {
    /// Point count in the compact finite-run encoding.
    pub point_count: u32,
    /// Resident point bytes at [`POINT_STRIDE_BYTES`].
    pub point_bytes: u64,
    /// Resident run-id bytes at [`RUN_ID_STRIDE_BYTES`].
    pub run_id_bytes: u64,
    /// Vertices submitted by the segment strip.
    pub segment_vertex_count: u64,
    /// Vertices submitted by the join strip. Zero for Round joins.
    pub join_vertex_count: u64,
    /// Vertices submitted by the Round cap/join disc pass.
    pub disc_vertex_count: u64,
    /// Draw calls submitted by the Round cap/join disc pass.
    pub disc_draw_calls: u32,
    /// Total vertices submitted by all passes.
    pub total_vertex_count: u64,
    /// Total non-indexed draw calls across all passes.
    pub draw_calls: u32,
    /// Number of finite runs.
    pub run_count: u32,
}

impl LineResourcePlan {
    /// Compute the Butt/Miter baseline plan for one prepared line.
    ///
    /// This compatibility entry keeps existing callers and tests on the
    /// original 12N/two-draw baseline. Use [`Self::from_prepared_with`] when the
    /// selected cap/join can enable the Round disc pass.
    pub fn from_prepared(prepared: &PreparedLine) -> Result<Self, LineError> {
        Self::from_prepared_with(prepared, LineAppearance::default(), 0)
    }

    /// Compute checked CPU/GPU capacities for one prepared line and appearance.
    ///
    /// `arc_segments` is the fan sector count used by the Round disc pass. It is
    /// ignored for Butt/Miter/Bevel plans and must be in
    /// `MIN_ARC_SEGMENTS..=MAX_ARC_SEGMENTS` when any Round cap/join is used.
    pub fn from_prepared_with(
        prepared: &PreparedLine,
        appearance: LineAppearance,
        arc_segments: u32,
    ) -> Result<Self, LineError> {
        let round_cap = appearance.cap == LineCap::Round;
        let round_join = appearance.join == LineJoin::Round;
        if (round_cap || round_join)
            && !(MIN_ARC_SEGMENTS..=MAX_ARC_SEGMENTS).contains(&arc_segments)
        {
            return Err(LineError::InvalidConfiguration {
                name: "arc_segments",
            });
        }
        let point_count =
            u32::try_from(prepared.point_count()).map_err(|_| LineError::LimitExceeded {
                resource: "points",
                required: prepared.point_count() as u64,
                limit: u64::from(u32::MAX),
            })?;
        let point_bytes = u64::from(point_count)
            .checked_mul(POINT_STRIDE_BYTES)
            .ok_or(LineError::LimitExceeded {
                resource: "point bytes",
                required: u64::MAX,
                limit: u64::MAX,
            })?;
        let run_id_bytes = u64::from(point_count)
            .checked_mul(RUN_ID_STRIDE_BYTES)
            .ok_or(LineError::LimitExceeded {
                resource: "run id bytes",
                required: u64::MAX,
                limit: u64::MAX,
            })?;
        let segment_vertex_count = u64::from(point_count)
            .checked_mul(VERTICES_PER_NODE)
            .ok_or(LineError::LimitExceeded {
                resource: "segment vertices",
                required: u64::MAX,
                limit: u64::MAX,
            })?;
        let join_vertex_count = if round_join { 0 } else { segment_vertex_count };
        let run_count =
            u32::try_from(prepared.runs().len()).map_err(|_| LineError::LimitExceeded {
                resource: "runs",
                required: prepared.runs().len() as u64,
                limit: u64::from(u32::MAX),
            })?;

        let mut disc_nodes = 0_u64;
        let mut disc_draw_calls = 0_u32;
        for run in prepared.runs() {
            let length = run.end - run.start;
            if length < 2 {
                continue;
            }
            if round_cap && round_join {
                disc_nodes += u64::from(length);
                disc_draw_calls =
                    disc_draw_calls
                        .checked_add(1)
                        .ok_or(LineError::LimitExceeded {
                            resource: "disc draw calls",
                            required: u64::MAX,
                            limit: u64::from(u32::MAX),
                        })?;
            } else if round_join {
                if length >= 3 {
                    disc_nodes += u64::from(length - 2);
                    disc_draw_calls =
                        disc_draw_calls
                            .checked_add(1)
                            .ok_or(LineError::LimitExceeded {
                                resource: "disc draw calls",
                                required: u64::MAX,
                                limit: u64::from(u32::MAX),
                            })?;
                }
            } else if round_cap {
                disc_nodes += 2;
                disc_draw_calls =
                    disc_draw_calls
                        .checked_add(2)
                        .ok_or(LineError::LimitExceeded {
                            resource: "disc draw calls",
                            required: u64::MAX,
                            limit: u64::from(u32::MAX),
                        })?;
            }
        }
        let disc_vertex_count = disc_nodes
            .checked_mul(u64::from(arc_segments))
            .and_then(|value| value.checked_mul(3))
            .ok_or(LineError::LimitExceeded {
                resource: "disc vertices",
                required: u64::MAX,
                limit: u64::MAX,
            })?;
        let total_vertex_count = segment_vertex_count
            .checked_add(join_vertex_count)
            .and_then(|value| value.checked_add(disc_vertex_count))
            .ok_or(LineError::LimitExceeded {
                resource: "total vertices",
                required: u64::MAX,
                limit: u64::MAX,
            })?;
        let mut draw_calls = u64::from(run_count);
        if !round_join {
            draw_calls =
                draw_calls
                    .checked_add(u64::from(run_count))
                    .ok_or(LineError::LimitExceeded {
                        resource: "draw calls",
                        required: u64::MAX,
                        limit: u64::from(u32::MAX),
                    })?;
        }
        draw_calls =
            draw_calls
                .checked_add(u64::from(disc_draw_calls))
                .ok_or(LineError::LimitExceeded {
                    resource: "draw calls",
                    required: u64::MAX,
                    limit: u64::from(u32::MAX),
                })?;
        let draw_calls = u32::try_from(draw_calls).map_err(|_| LineError::LimitExceeded {
            resource: "draw calls",
            required: draw_calls,
            limit: u64::from(u32::MAX),
        })?;
        Ok(Self {
            point_count,
            point_bytes,
            run_id_bytes,
            segment_vertex_count,
            join_vertex_count,
            disc_vertex_count,
            disc_draw_calls,
            total_vertex_count,
            draw_calls,
            run_count,
        })
    }
}

/// Choose the Round fan sector count for a physical half-width.
///
/// The chord sagitta of a regular `N`-sector polygon is
/// `h * (1 - cos(pi / N))`. The target keeps that error at or below
/// [`ARC_SAGITTA_PX`] while bounding the per-disc vertex cost.
fn arc_segments_for_half_width(half_width_px: f64) -> Result<u32, LineError> {
    if !half_width_px.is_finite() || half_width_px <= 0.0 {
        return Err(LineError::InvalidConfiguration { name: "half_width" });
    }
    if half_width_px <= ARC_SAGITTA_PX {
        return Ok(MIN_ARC_SEGMENTS);
    }
    let ratio = 1.0 - ARC_SAGITTA_PX / half_width_px;
    let sectors = (std::f64::consts::PI / ratio.acos()).ceil();
    let sectors = if sectors.is_finite() {
        sectors.clamp(f64::from(MIN_ARC_SEGMENTS), f64::from(MAX_ARC_SEGMENTS)) as u32
    } else {
        MAX_ARC_SEGMENTS
    };
    Ok(sectors)
}

/// Inputs for one resident-line update.
pub(crate) struct LineUpdateInput<'a> {
    pub(crate) line: &'a Line2D,
    pub(crate) view: &'a LineView,
    pub(crate) appearance: LineAppearance,
    pub(crate) width_px: f32,
    pub(crate) target: LineTargetInfo,
}

/// CPU/GPU work reported by one prepare call.
#[derive(Debug)]
pub(crate) struct LineUpdate {
    pub(crate) runs: Vec<Range<u32>>,
    pub(crate) plan: LineResourcePlan,
    pub(crate) appearance: LineAppearance,
    pub(crate) arc_segments: u32,
    pub(crate) point_upload_bytes: u64,
    pub(crate) run_id_upload_bytes: u64,
    pub(crate) uniform_upload_bytes: u64,
    pub(crate) buffer_creations: u32,
    pub(crate) scanned_points: usize,
}

struct LineBuffers {
    points: wgpu::Buffer,
    run_ids: wgpu::Buffer,
    uniform: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    point_capacity_bytes: u64,
    run_id_capacity_bytes: u64,
}

/// Resident GPU state for one line.
///
/// The point buffer and run-id buffer are written only when the committed data
/// revision changes or capacity grows. View, style and target-size changes only
/// update the 64-byte uniform.
pub(crate) struct LineResources {
    preparer: LinePreparer,
    bind_group_layout: wgpu::BindGroupLayout,
    buffers: Option<LineBuffers>,
    uniform_key: Option<UniformKey>,
    resident_data_revision: Option<Revision>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct UniformKey {
    data: Revision,
    style: LineStyle,
    view: LineView,
    appearance: LineAppearance,
    width: u32,
    height: u32,
}

impl LineResources {
    pub(crate) fn new(bind_group_layout: &wgpu::BindGroupLayout) -> Self {
        Self {
            preparer: LinePreparer::default(),
            bind_group_layout: bind_group_layout.clone(),
            buffers: None,
            uniform_key: None,
            resident_data_revision: None,
        }
    }

    pub(crate) fn bind_group(&self) -> Option<&wgpu::BindGroup> {
        self.buffers.as_ref().map(|buffers| &buffers.bind_group)
    }

    pub(crate) fn update(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        input: LineUpdateInput<'_>,
    ) -> Result<LineUpdate, LineError> {
        let line = input.line;
        let view = input.view;
        let appearance = input.appearance;
        let width_px = input.width_px;
        let target = input.target;
        let resident_revision = self.resident_data_revision;
        let outcome = self.preparer.prepare(line, view)?;
        let prepared = outcome.prepared;
        let half_width = width_px * 0.5;
        let arc_segments = arc_segments_for_half_width(f64::from(half_width))?;
        let plan = LineResourcePlan::from_prepared_with(prepared, appearance, arc_segments)?;
        let data_changed =
            outcome.data_changed || resident_revision != Some(prepared.data_revision());
        let scanned_points = outcome.scanned_points;
        let runs = prepared.runs().to_vec();
        let point_count = prepared.point_count();
        let anchor_offset = view.anchor_offset(prepared.anchor());
        let scale = view.scale();
        let data_revision = prepared.data_revision();
        let limit = storage_buffer_limit(device);
        if plan.point_bytes > limit || plan.run_id_bytes > limit {
            return Err(LineError::LimitExceeded {
                resource: "storage buffer bytes",
                required: plan.point_bytes.max(plan.run_id_bytes),
                limit,
            });
        }
        let (point_upload, run_upload) = if data_changed && point_count > 0 {
            (pack_points(prepared)?, pack_run_ids(prepared)?)
        } else {
            (Vec::new(), Vec::new())
        };
        // The prepared borrow ends here; mutable resource updates follow.

        if point_count == 0 {
            return Ok(LineUpdate {
                runs,
                plan,
                appearance,
                arc_segments,
                point_upload_bytes: 0,
                run_id_upload_bytes: 0,
                uniform_upload_bytes: 0,
                buffer_creations: 0,
                scanned_points,
            });
        }

        let mut buffer_creations = 0;
        if self.buffers.is_none()
            || self.buffers.as_ref().is_some_and(|buffers| {
                buffers.point_capacity_bytes < plan.point_bytes
                    || buffers.run_id_capacity_bytes < plan.run_id_bytes
            })
        {
            buffer_creations += self.ensure_buffers(device, plan.point_bytes, plan.run_id_bytes)?;
        }

        let mut point_upload_bytes = 0;
        let mut run_id_upload_bytes = 0;
        if data_changed {
            let buffers = self
                .buffers
                .as_ref()
                .ok_or(LineError::InvalidConfiguration {
                    name: "line buffers",
                })?;
            queue.write_buffer(&buffers.points, 0, &point_upload);
            queue.write_buffer(&buffers.run_ids, 0, &run_upload);
            point_upload_bytes = point_upload.len() as u64;
            run_id_upload_bytes = run_upload.len() as u64;
            self.resident_data_revision = Some(data_revision);
        }

        let key = UniformKey {
            data: data_revision,
            style: line.style(),
            view: *view,
            appearance,
            width: target.width,
            height: target.height,
        };
        let mut uniform_upload_bytes = 0;
        if self.uniform_key != Some(key) {
            let buffers = self
                .buffers
                .as_ref()
                .ok_or(LineError::InvalidConfiguration {
                    name: "line uniform buffer",
                })?;
            let uniforms = LineUniforms::new(LineUniformInput {
                anchor_offset,
                scale,
                target,
                half_width,
                appearance,
                arc_segments,
                color_srgb: line.style().color,
                point_count: plan.point_count,
            })?;
            queue.write_buffer(&buffers.uniform, 0, &uniforms.to_bytes());
            self.uniform_key = Some(key);
            uniform_upload_bytes = UNIFORM_BYTES;
        }

        Ok(LineUpdate {
            runs,
            plan,
            appearance,
            arc_segments,
            point_upload_bytes,
            run_id_upload_bytes,
            uniform_upload_bytes,
            buffer_creations,
            scanned_points,
        })
    }

    fn ensure_buffers(
        &mut self,
        device: &wgpu::Device,
        point_bytes: u64,
        run_id_bytes: u64,
    ) -> Result<u32, LineError> {
        let limit = storage_buffer_limit(device);
        let point_capacity = grow_bytes(point_bytes, limit)?;
        let run_capacity = grow_bytes(run_id_bytes, limit)?;
        let points = create_storage_buffer(device, "GX line points", point_capacity);
        let run_ids = create_storage_buffer(device, "GX line run ids", run_capacity);
        let uniform = self
            .buffers
            .as_ref()
            .map(|buffers| buffers.uniform.clone())
            .unwrap_or_else(|| create_uniform_buffer(device));
        let bind_group =
            create_bind_group(device, &self.bind_group_layout, &points, &run_ids, &uniform);
        self.buffers = Some(LineBuffers {
            points,
            run_ids,
            uniform,
            bind_group,
            point_capacity_bytes: point_capacity,
            run_id_capacity_bytes: run_capacity,
        });
        Ok(1)
    }
}

fn storage_buffer_limit(device: &wgpu::Device) -> u64 {
    device
        .limits()
        .max_buffer_size
        .min(device.limits().max_storage_buffer_binding_size)
}

fn grow_bytes(required: u64, limit: u64) -> Result<u64, LineError> {
    if required == 0 || required > limit {
        return Err(LineError::LimitExceeded {
            resource: "storage buffer bytes",
            required,
            limit,
        });
    }
    let target = required
        .next_power_of_two()
        .max(MIN_BUFFER_BYTES)
        .min(limit);
    Ok(target.max(required))
}

fn create_storage_buffer(device: &wgpu::Device, label: &str, size: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn create_uniform_buffer(device: &wgpu::Device) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("GX line uniform"),
        size: UNIFORM_BYTES,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn create_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    points: &wgpu::Buffer,
    run_ids: &wgpu::Buffer,
    uniform: &wgpu::Buffer,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("GX line bind group"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: points.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: run_ids.as_entire_binding(),
            },
        ],
    })
}

fn pack_points(prepared: &PreparedLine) -> Result<Vec<u8>, LineError> {
    let mut bytes = Vec::new();
    let capacity = prepared
        .point_count()
        .checked_mul(POINT_STRIDE_BYTES as usize)
        .ok_or(LineError::LimitExceeded {
            resource: "point bytes",
            required: u64::MAX,
            limit: u64::MAX,
        })?;
    bytes
        .try_reserve(capacity)
        .map_err(|_| LineError::AllocationFailed)?;
    for point in prepared.points() {
        bytes.extend_from_slice(&point[0].to_le_bytes());
        bytes.extend_from_slice(&point[1].to_le_bytes());
    }
    if bytes.len() != capacity {
        return Err(LineError::InvalidConfiguration {
            name: "point encoding length",
        });
    }
    Ok(bytes)
}

fn pack_run_ids(prepared: &PreparedLine) -> Result<Vec<u8>, LineError> {
    let capacity = prepared
        .point_count()
        .checked_mul(RUN_ID_STRIDE_BYTES as usize)
        .ok_or(LineError::LimitExceeded {
            resource: "run id bytes",
            required: u64::MAX,
            limit: u64::MAX,
        })?;
    let mut bytes = Vec::new();
    bytes
        .try_reserve(capacity)
        .map_err(|_| LineError::AllocationFailed)?;
    for (index, run) in prepared.runs().iter().enumerate() {
        let run_id = u32::try_from(index).map_err(|_| LineError::LimitExceeded {
            resource: "run ids",
            required: index as u64,
            limit: u64::from(u32::MAX),
        })?;
        for _ in run.start..run.end {
            bytes.extend_from_slice(&run_id.to_le_bytes());
        }
    }
    if bytes.len() != capacity {
        return Err(LineError::InvalidConfiguration {
            name: "run id coverage",
        });
    }
    Ok(bytes)
}

/// Inputs for one 64-byte line uniform write.
struct LineUniformInput {
    anchor_offset: [f64; 2],
    scale: [f64; 2],
    target: LineTargetInfo,
    half_width: f32,
    appearance: LineAppearance,
    arc_segments: u32,
    color_srgb: [f32; 4],
    point_count: u32,
}

/// 64-byte uniform layout. Offsets must match `Uniforms` in `line.wgsl`.
struct LineUniforms {
    anchor_offset: [f32; 2],
    scale: [f32; 2],
    viewport: [f32; 2],
    half_width: f32,
    miter_limit: f32,
    color: [f32; 4],
    point_count: u32,
    join_mode: u32,
    cap_mode: u32,
    arc_segments: u32,
}

impl LineUniforms {
    fn new(input: LineUniformInput) -> Result<Self, LineError> {
        let anchor_offset = [
            finite_f32(input.anchor_offset[0], "anchor_offset")?,
            finite_f32(input.anchor_offset[1], "anchor_offset")?,
        ];
        let scale = [
            finite_f32(input.scale[0], "scale")?,
            finite_f32(input.scale[1], "scale")?,
        ];
        if !input.half_width.is_finite() || input.half_width <= 0.0 {
            return Err(LineError::InvalidConfiguration { name: "half_width" });
        }
        if !(MIN_ARC_SEGMENTS..=MAX_ARC_SEGMENTS).contains(&input.arc_segments) {
            return Err(LineError::InvalidConfiguration {
                name: "arc_segments",
            });
        }
        let join_mode = match input.appearance.join {
            LineJoin::Miter => 0,
            LineJoin::Bevel => 1,
            LineJoin::Round => 2,
        };
        let cap_mode = match input.appearance.cap {
            LineCap::Butt => 0,
            LineCap::Round => 1,
            LineCap::Square => {
                return Err(LineError::Unsupported {
                    feature: "square cap",
                });
            }
        };
        Ok(Self {
            anchor_offset,
            scale,
            viewport: [input.target.width as f32, input.target.height as f32],
            half_width: input.half_width,
            miter_limit: input.appearance.miter_limit,
            color: [
                srgb_to_linear(input.color_srgb[0]),
                srgb_to_linear(input.color_srgb[1]),
                srgb_to_linear(input.color_srgb[2]),
                input.color_srgb[3],
            ],
            point_count: input.point_count,
            join_mode,
            cap_mode,
            arc_segments: input.arc_segments,
        })
    }

    fn to_bytes(&self) -> [u8; UNIFORM_BYTES as usize] {
        let mut bytes = [0_u8; UNIFORM_BYTES as usize];
        put_f32(&mut bytes, 0, self.anchor_offset[0]);
        put_f32(&mut bytes, 4, self.anchor_offset[1]);
        put_f32(&mut bytes, 8, self.scale[0]);
        put_f32(&mut bytes, 12, self.scale[1]);
        put_f32(&mut bytes, 16, self.viewport[0]);
        put_f32(&mut bytes, 20, self.viewport[1]);
        put_f32(&mut bytes, 24, self.half_width);
        put_f32(&mut bytes, 28, self.miter_limit);
        put_f32(&mut bytes, 32, self.color[0]);
        put_f32(&mut bytes, 36, self.color[1]);
        put_f32(&mut bytes, 40, self.color[2]);
        put_f32(&mut bytes, 44, self.color[3]);
        put_u32(&mut bytes, 48, self.point_count);
        put_u32(&mut bytes, 52, self.join_mode);
        put_u32(&mut bytes, 56, self.cap_mode);
        put_u32(&mut bytes, 60, self.arc_segments);
        bytes
    }
}

fn finite_f32(value: f64, name: &'static str) -> Result<f32, LineError> {
    let encoded = value as f32;
    if !encoded.is_finite() {
        return Err(LineError::InvalidConfiguration { name });
    }
    Ok(encoded)
}

fn srgb_to_linear(value: f32) -> f32 {
    if value <= 0.040_45 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

fn put_f32(bytes: &mut [u8], offset: usize, value: f32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn put_u32(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

#[cfg(test)]
mod tests {
    use super::{LineUniforms, UNIFORM_BYTES};
    use crate::render::line::pipeline::LineTargetInfo;
    use crate::render::line::{LineAppearance, LineCap, LineJoin};

    #[test]
    fn uniform_byte_layout_matches_wgsl_offsets() {
        let uniforms = LineUniforms {
            anchor_offset: [1.0, 2.0],
            scale: [3.0, 4.0],
            viewport: [800.0, 600.0],
            half_width: 2.5,
            miter_limit: 4.0,
            color: [0.1, 0.2, 0.3, 1.0],
            point_count: 7,
            join_mode: 0,
            cap_mode: 0,
            arc_segments: 24,
        };
        let bytes = uniforms.to_bytes();
        assert_eq!(bytes.len(), UNIFORM_BYTES as usize);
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
        assert_eq!(f32_at(4), 2.0);
        assert_eq!(f32_at(8), 3.0);
        assert_eq!(f32_at(12), 4.0);
        assert_eq!(f32_at(16), 800.0);
        assert_eq!(f32_at(20), 600.0);
        assert_eq!(f32_at(24), 2.5);
        assert_eq!(f32_at(28), 4.0);
        assert_eq!(f32_at(32), 0.1);
        assert_eq!(f32_at(36), 0.2);
        assert_eq!(f32_at(40), 0.3);
        assert_eq!(f32_at(44), 1.0);
        assert_eq!(u32_at(48), 7);
        assert_eq!(u32_at(52), 0);
        assert_eq!(u32_at(56), 0);
        assert_eq!(u32_at(60), 24);
    }

    fn arc_segments(value: f64) -> u32 {
        match super::arc_segments_for_half_width(value) {
            Ok(value) => value,
            Err(error) => panic!("arc segment calculation failed: {error}"),
        }
    }

    #[test]
    fn arc_segments_track_half_width_and_stay_bounded() {
        assert_eq!(arc_segments(0.1), 8);
        assert_eq!(arc_segments(1.0), 8);
        let medium = arc_segments(10.0);
        assert!((12..=20).contains(&medium), "unexpected medium N={medium}");
        assert_eq!(arc_segments(1000.0), 32);
        assert!(super::arc_segments_for_half_width(0.0).is_err());
        assert!(super::arc_segments_for_half_width(f64::NAN).is_err());
    }

    #[test]
    fn uniform_round_modes_and_arc_segments_are_encoded() {
        let uniforms = match LineUniforms::new(super::LineUniformInput {
            anchor_offset: [0.0, 0.0],
            scale: [64.0, 48.0],
            target: LineTargetInfo {
                width: 640,
                height: 480,
                sample_count: 4,
            },
            half_width: 3.0,
            appearance: LineAppearance {
                cap: LineCap::Round,
                join: LineJoin::Round,
                miter_limit: 4.0,
            },
            arc_segments: 24,
            color_srgb: [0.0, 0.0, 0.0, 1.0],
            point_count: 9,
        }) {
            Ok(value) => value,
            Err(error) => panic!("round uniform failed: {error}"),
        };
        let bytes = uniforms.to_bytes();
        let u32_at = |offset: usize| {
            let mut slot = [0_u8; 4];
            slot.copy_from_slice(&bytes[offset..offset + 4]);
            u32::from_le_bytes(slot)
        };
        assert_eq!(u32_at(48), 9);
        assert_eq!(u32_at(52), 2);
        assert_eq!(u32_at(56), 1);
        assert_eq!(u32_at(60), 24);
    }
}
