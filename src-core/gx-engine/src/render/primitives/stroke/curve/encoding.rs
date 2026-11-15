//! Curve compute parameters and explicit upload byte encoding.
use super::super::LineError;
use super::prepare::PreparedCurve;
use super::resources::{COMMAND_STRIDE_BYTES, CURVE_PARAMS_BYTES, GENERATED_POINT_STRIDE_BYTES};
use crate::render::core::memory::upload::FrameUploads;

/// 48-byte compute parameter block. Offsets must match `CurveParams` in
/// `flatten.wgsl`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct CurveParams {
    pub(super) scale: [f32; 2],
    pub(super) tolerance_px: f32,
    pub(super) max_depth: u32,
    pub(super) command_count: u32,
    pub(super) max_leaves: u32,
    pub(super) point_capacity: u32,
    pub(super) join_stride: u32,
    pub(super) cap_vertices: u32,
}

impl CurveParams {
    pub(super) fn to_bytes(self) -> [u8; CURVE_PARAMS_BYTES as usize] {
        let mut bytes = [0_u8; CURVE_PARAMS_BYTES as usize];
        put_f32(&mut bytes, 0, self.scale[0]);
        put_f32(&mut bytes, 4, self.scale[1]);
        put_f32(&mut bytes, 8, self.tolerance_px);
        put_u32(&mut bytes, 12, self.max_depth);
        put_u32(&mut bytes, 16, self.command_count);
        put_u32(&mut bytes, 20, self.max_leaves);
        put_u32(&mut bytes, 24, self.point_capacity);
        put_u32(&mut bytes, 28, self.join_stride);
        put_u32(&mut bytes, 32, self.cap_vertices);
        bytes
    }
}

pub(super) fn write_commands(
    queue: &wgpu::Queue,
    uploads: &mut FrameUploads,
    buffer: &wgpu::Buffer,
    prepared: &PreparedCurve,
) -> Result<(), LineError> {
    let stride = COMMAND_STRIDE_BYTES as usize;
    let mut bytes = Vec::new();
    bytes
        .try_reserve(prepared.commands().len() * stride)
        .map_err(|_| LineError::AllocationFailed)?;
    for command in prepared.commands() {
        push_point(&mut bytes, command.p0);
        push_point(&mut bytes, command.p1);
        push_point(&mut bytes, command.p2);
        push_point(&mut bytes, command.p3);
        bytes.extend_from_slice(&command.run_id.to_le_bytes());
        bytes.extend_from_slice(&command.flags.to_le_bytes());
    }
    debug_assert_eq!(bytes.len(), prepared.commands().len() * stride);
    uploads.write(queue, buffer, 0, &bytes);
    Ok(())
}

pub(super) fn write_local_points(
    queue: &wgpu::Queue,
    uploads: &mut FrameUploads,
    buffer: &wgpu::Buffer,
    points: &[[f32; 2]],
) -> Result<(), LineError> {
    let mut bytes = Vec::new();
    bytes
        .try_reserve(points.len() * GENERATED_POINT_STRIDE_BYTES as usize)
        .map_err(|_| LineError::AllocationFailed)?;
    for point in points {
        push_point(&mut bytes, *point);
    }
    uploads.write(queue, buffer, 0, &bytes);
    Ok(())
}

pub(super) fn write_u32s(
    queue: &wgpu::Queue,
    uploads: &mut FrameUploads,
    buffer: &wgpu::Buffer,
    values: &[u32],
) -> Result<(), LineError> {
    let mut bytes = Vec::new();
    bytes
        .try_reserve(values.len() * 4)
        .map_err(|_| LineError::AllocationFailed)?;
    for value in values {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    uploads.write(queue, buffer, 0, &bytes);
    Ok(())
}

fn push_point(bytes: &mut Vec<u8>, point: [f32; 2]) {
    bytes.extend_from_slice(&point[0].to_le_bytes());
    bytes.extend_from_slice(&point[1].to_le_bytes());
}

fn put_f32(bytes: &mut [u8], offset: usize, value: f32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn put_u32(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}
