//! The instance descriptor ABI: one 64-byte record per short line.
//!
//! This module is the only place that knows the byte layout. It holds no device
//! state and performs no upload; [`super::resources`] owns the buffer, and
//! `instanced.wgsl` mirrors the same struct.

/// Bytes per instance descriptor.
pub(crate) const INSTANCE_STRIDE_BYTES: u64 = 64;

/// Painter ranks the depth route admits.
///
/// The product's depth formula is `1 - (rank + 1) / RANK_CAP`, so this must
/// match `RANK_CAP` in the depth route
/// (`crate::render::backends::offscreen::depth`); the route's own tests
/// assert the same value. This primitive module does not depend on the
/// backend tree.
#[cfg(test)]
pub(crate) const INSTANCE_RANK_CAP: u32 = 65_536;

/// One 2-point short line, encoded for `vs_segment`.
///
/// The layout mirrors `struct Instance` in `instanced.wgsl`; every field is
/// written at its documented byte offset so the Rust ABI and the WGSL struct
/// cannot drift apart silently.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct InstanceDescriptor {
    /// f64 anchor offset from the view origin, encoded as f32. Offset 0.
    pub(crate) anchor_offset: [f32; 2],
    /// Signed display pixels per data unit. Offset 8.
    pub(crate) scale: [f32; 2],
    /// Target width and height in physical pixels. Offset 16.
    pub(crate) viewport: [f32; 2],
    /// Half the stroke width in display pixels. Offset 24.
    pub(crate) half_width: f32,
    /// First point index for this artist inside the shared point buffer.
    /// Offset 28.
    pub(crate) point_base: u32,
    /// Linear RGB and straight alpha, matching the product uniform. Offset 32.
    pub(crate) color: [f32; 4],
    /// Painter-order position across the whole frame. Offset 48.
    pub(crate) painter_rank: u32,
    /// Padding to the 64-byte stride. Offset 52.
    pub(crate) pad0: u32,
    /// Padding to the 64-byte stride. Offset 56.
    pub(crate) pad1: u32,
    /// Padding to the 64-byte stride. Offset 60.
    pub(crate) pad2: u32,
}

impl InstanceDescriptor {
    /// Encode the descriptor at its fixed byte offsets.
    pub(crate) fn to_bytes(self) -> [u8; INSTANCE_STRIDE_BYTES as usize] {
        let mut bytes = [0_u8; INSTANCE_STRIDE_BYTES as usize];
        put_f32(&mut bytes, 0, self.anchor_offset[0]);
        put_f32(&mut bytes, 4, self.anchor_offset[1]);
        put_f32(&mut bytes, 8, self.scale[0]);
        put_f32(&mut bytes, 12, self.scale[1]);
        put_f32(&mut bytes, 16, self.viewport[0]);
        put_f32(&mut bytes, 20, self.viewport[1]);
        put_f32(&mut bytes, 24, self.half_width);
        put_u32(&mut bytes, 28, self.point_base);
        put_f32(&mut bytes, 32, self.color[0]);
        put_f32(&mut bytes, 36, self.color[1]);
        put_f32(&mut bytes, 40, self.color[2]);
        put_f32(&mut bytes, 44, self.color[3]);
        put_u32(&mut bytes, 48, self.painter_rank);
        put_u32(&mut bytes, 52, self.pad0);
        put_u32(&mut bytes, 56, self.pad1);
        put_u32(&mut bytes, 60, self.pad2);
        bytes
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
    use super::{INSTANCE_RANK_CAP, INSTANCE_STRIDE_BYTES, InstanceDescriptor};

    #[test]
    fn descriptor_stride_is_64_bytes() {
        assert_eq!(
            core::mem::size_of::<InstanceDescriptor>(),
            INSTANCE_STRIDE_BYTES as usize
        );
        assert_eq!(core::mem::align_of::<InstanceDescriptor>(), 4);
    }

    #[test]
    fn byte_layout_matches_wgsl_offsets() {
        let descriptor = InstanceDescriptor {
            anchor_offset: [1.0, 2.0],
            scale: [3.0, 4.0],
            viewport: [640.0, 480.0],
            half_width: 2.5,
            point_base: 7,
            color: [0.1, 0.2, 0.3, 0.4],
            painter_rank: 9,
            pad0: 0,
            pad1: 0,
            pad2: 0,
        };
        let bytes = descriptor.to_bytes();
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
        assert_eq!(f32_at(16), 640.0);
        assert_eq!(f32_at(20), 480.0);
        assert_eq!(f32_at(24), 2.5);
        assert_eq!(u32_at(28), 7);
        assert_eq!(f32_at(32).to_bits(), 0.1_f32.to_bits());
        assert_eq!(f32_at(36).to_bits(), 0.2_f32.to_bits());
        assert_eq!(f32_at(40).to_bits(), 0.3_f32.to_bits());
        assert_eq!(f32_at(44).to_bits(), 0.4_f32.to_bits());
        assert_eq!(u32_at(48), 9);
        assert_eq!(u32_at(52), 0);
        assert_eq!(u32_at(56), 0);
        assert_eq!(u32_at(60), 0);
    }

    #[test]
    fn rank_cap_matches_the_depth_route() {
        assert_eq!(INSTANCE_RANK_CAP, 65_536);
    }
}
