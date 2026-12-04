//! Dash run/pattern packing and uniform byte ABI.
use super::super::{LineCap, LineError, LineJoin, LineTargetInfo};
use super::resources::{DASH_UNIFORM_BYTES, PATTERN_BYTES, PATTERN_VALUES};
use super::{MAX_DASH_INTERVALS, ScaledDash};
use std::ops::Range;

pub(super) fn pack_run_ranges(runs: &[Range<u32>]) -> Result<Vec<u8>, LineError> {
    let mut bytes = Vec::new();
    bytes
        .try_reserve(runs.len().saturating_mul(8))
        .map_err(|_| LineError::AllocationFailed)?;
    for run in runs {
        bytes.extend_from_slice(&run.start.to_le_bytes());
        bytes.extend_from_slice(&run.end.to_le_bytes());
    }
    Ok(bytes)
}

pub(super) fn pack_pattern(scaled: &ScaledDash) -> Result<Vec<u8>, LineError> {
    let mut values = [0.0_f32; PATTERN_VALUES];
    let count =
        usize::try_from(scaled.interval_count).map_err(|_| LineError::InvalidConfiguration {
            name: "dash interval count",
        })?;
    if count == 0 || count > MAX_DASH_INTERVALS {
        return Err(LineError::InvalidConfiguration {
            name: "dash interval count",
        });
    }
    values[..count].copy_from_slice(&scaled.intervals_px[..count]);
    values[MAX_DASH_INTERVALS..MAX_DASH_INTERVALS + count + 1]
        .copy_from_slice(&scaled.prefix_px[..count + 1]);
    let mut bytes = Vec::new();
    bytes
        .try_reserve(PATTERN_BYTES as usize)
        .map_err(|_| LineError::AllocationFailed)?;
    for value in values {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    Ok(bytes)
}

pub(super) struct DashUniforms {
    anchor_offset: [f32; 2],
    scale: [f32; 2],
    viewport: [f32; 2],
    half_width: f32,
    miter_limit: f32,
    color: [f32; 4],
    point_count: u32,
    run_count: u32,
    cap_mode: u32,
    join_mode: u32,
    interval_count: u32,
    arc_segments: u32,
    vertex_capacity: u32,
    period_px: f32,
    offset_phase_px: f32,
}

impl DashUniforms {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn new(
        anchor_offset: [f64; 2],
        scale: [f64; 2],
        target: LineTargetInfo,
        half_width: f32,
        scaled: ScaledDash,
        color_srgb: [f32; 4],
        point_count: u32,
        run_count: u32,
        vertex_capacity: u32,
    ) -> Result<Self, LineError> {
        let anchor_offset = [
            finite_f32(anchor_offset[0], "dash anchor_offset")?,
            finite_f32(anchor_offset[1], "dash anchor_offset")?,
        ];
        let scale = [
            finite_f32(scale[0], "dash scale")?,
            finite_f32(scale[1], "dash scale")?,
        ];
        if !half_width.is_finite() || half_width <= 0.0 {
            return Err(LineError::InvalidConfiguration {
                name: "dash half_width",
            });
        }
        let cap_mode = match scaled.cap {
            LineCap::Butt => 0,
            LineCap::Round => 1,
            LineCap::Square => 2,
        };
        let join_mode = match scaled.join {
            LineJoin::Miter => 0,
            LineJoin::Bevel => 1,
            LineJoin::Round => 2,
        };
        Ok(Self {
            anchor_offset,
            scale,
            viewport: [target.width as f32, target.height as f32],
            half_width,
            miter_limit: scaled.miter_limit,
            color: [
                srgb_to_linear(color_srgb[0]),
                srgb_to_linear(color_srgb[1]),
                srgb_to_linear(color_srgb[2]),
                color_srgb[3],
            ],
            point_count,
            run_count,
            cap_mode,
            join_mode,
            interval_count: scaled.interval_count,
            arc_segments: scaled.arc_segments,
            vertex_capacity,
            period_px: scaled.period_px,
            offset_phase_px: scaled.offset_phase_px,
        })
    }

    pub(super) fn to_bytes(&self) -> [u8; DASH_UNIFORM_BYTES as usize] {
        let mut bytes = [0_u8; DASH_UNIFORM_BYTES as usize];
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
        put_u32(&mut bytes, 52, self.run_count);
        put_u32(&mut bytes, 56, self.cap_mode);
        put_u32(&mut bytes, 60, self.join_mode);
        put_u32(&mut bytes, 64, self.interval_count);
        put_u32(&mut bytes, 68, self.arc_segments);
        put_u32(&mut bytes, 72, self.vertex_capacity);
        put_f32(&mut bytes, 80, self.period_px);
        put_f32(&mut bytes, 84, self.offset_phase_px);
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
