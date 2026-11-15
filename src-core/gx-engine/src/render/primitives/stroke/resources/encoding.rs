//! Explicit byte packing for the solid shader ABI.
#[cfg(test)]
use super::arc_segments_for_half_width;
use super::{
    LineAppearance, LineCap, LineError, LineJoin, LineTargetInfo, POINT_STRIDE_BYTES, PreparedLine,
    RUN_ID_STRIDE_BYTES, UNIFORM_BYTES,
};
use super::{MAX_ARC_SEGMENTS, MIN_ARC_SEGMENTS};
use crate::render::primitives::stroke::instanced::srgb_to_linear;

/// Encode one prepared line's points into `bytes`, replacing its contents.
///
/// The buffer is reused across frames, so a steady-state frame pays no
/// allocation here. Capacity is reserved before the clear so a failed reserve
/// leaves the caller's buffer untouched rather than truncated.
pub(super) fn pack_points_into(
    prepared: &PreparedLine,
    bytes: &mut Vec<u8>,
) -> Result<(), LineError> {
    let capacity = prepared
        .point_count()
        .checked_mul(POINT_STRIDE_BYTES as usize)
        .ok_or(LineError::LimitExceeded {
            resource: "point bytes",
            required: u64::MAX,
            limit: u64::MAX,
        })?;
    bytes.clear();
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
    Ok(())
}

pub(super) fn pack_run_ids(prepared: &PreparedLine) -> Result<Vec<u8>, LineError> {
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

/// Inputs for one 80-byte line uniform write.
pub(crate) struct LineUniformInput {
    pub(crate) anchor_offset: [f64; 2],
    pub(crate) scale: [f64; 2],
    pub(crate) target: LineTargetInfo,
    pub(crate) half_width: f32,
    pub(crate) appearance: LineAppearance,
    pub(crate) arc_segments: u32,
    pub(crate) color_srgb: [f32; 4],
    pub(crate) point_count: u32,
    /// First node index of this line inside the shared arena point buffers.
    pub(crate) point_base: u32,
}

/// 80-byte uniform layout. Offsets must match `Uniforms` in `line.wgsl` and
/// `depth_fs.wgsl`.
pub(crate) struct LineUniforms {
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
    point_base: u32,
}

impl LineUniforms {
    pub(crate) fn new(input: LineUniformInput) -> Result<Self, LineError> {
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
            LineCap::Square => 2,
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
            point_base: input.point_base,
        })
    }

    pub(crate) fn to_bytes(&self) -> [u8; UNIFORM_BYTES as usize] {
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
        put_u32(&mut bytes, 64, self.point_base);
        bytes
    }
}

pub(crate) fn finite_f32(value: f64, name: &'static str) -> Result<f32, LineError> {
    let encoded = value as f32;
    if !encoded.is_finite() {
        return Err(LineError::InvalidConfiguration { name });
    }
    Ok(encoded)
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
    use crate::render::primitives::stroke::pipeline::LineTargetInfo;
    use crate::render::primitives::stroke::{LineAppearance, LineCap, LineJoin};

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
            point_base: 0,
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
        assert_eq!(u32_at(64), 0);
        assert_eq!(u32_at(68), 0);
        assert_eq!(u32_at(76), 0);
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
            point_base: 0,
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

    #[test]
    fn uniform_square_cap_encodes_mode_two_without_disc_pass() {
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
                cap: LineCap::Square,
                join: LineJoin::Bevel,
                miter_limit: 4.0,
            },
            arc_segments: 8,
            color_srgb: [0.0, 0.0, 0.0, 1.0],
            point_count: 2,
            point_base: 0,
        }) {
            Ok(value) => value,
            Err(error) => panic!("square uniform failed: {error}"),
        };
        let bytes = uniforms.to_bytes();
        let u32_at = |offset: usize| {
            let mut slot = [0_u8; 4];
            slot.copy_from_slice(&bytes[offset..offset + 4]);
            u32::from_le_bytes(slot)
        };
        assert_eq!(u32_at(48), 2);
        assert_eq!(u32_at(52), 1);
        assert_eq!(u32_at(56), 2);
        assert_eq!(u32_at(60), 8);
    }
}
