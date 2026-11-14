//! 64-byte per-artist instance descriptor for the instanced short-line shader.
//!
//! The layout mirrors `struct Instance` in `instanced.wgsl`. Every field is
//! written at its documented byte offset so the Rust ABI and the WGSL struct
//! cannot drift apart silently.

/// Bytes per instance descriptor.
pub const INSTANCE_STRIDE_BYTES: u32 = 64;

/// One 2-point short line, encoded for `vs_segment`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct InstanceDescriptor {
    /// f64 anchor offset from the view origin, encoded as f32. Offset 0.
    pub anchor_offset: [f32; 2],
    /// Signed display pixels per data unit. Offset 8.
    pub scale: [f32; 2],
    /// Target width and height in physical pixels. Offset 16.
    pub viewport: [f32; 2],
    /// Half the stroke width in display pixels. Offset 24.
    pub half_width: f32,
    /// First point index for this artist inside the shared point buffer. Offset 28.
    pub point_base: u32,
    /// Linear RGB and straight alpha, matching the product uniform. Offset 32.
    pub color: [f32; 4],
    /// Painter-order position across the whole frame. Offset 48.
    pub painter_rank: u32,
    /// Padding to the 64-byte stride. Offset 52.
    pub pad0: u32,
    /// Padding to the 64-byte stride. Offset 56.
    pub pad1: u32,
    /// Padding to the 64-byte stride. Offset 60.
    pub pad2: u32,
}

impl InstanceDescriptor {
    /// Encode the descriptor at its fixed byte offsets.
    pub fn to_bytes(self) -> [u8; INSTANCE_STRIDE_BYTES as usize] {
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
    use super::{INSTANCE_STRIDE_BYTES, InstanceDescriptor};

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
        assert_eq!(f32_at(32), 0.1);
        assert_eq!(f32_at(36), 0.2);
        assert_eq!(f32_at(40), 0.3);
        assert_eq!(f32_at(44), 0.4);
        assert_eq!(u32_at(48), 9);
        assert_eq!(u32_at(52), 0);
        assert_eq!(u32_at(56), 0);
        assert_eq!(u32_at(60), 0);
    }
}
